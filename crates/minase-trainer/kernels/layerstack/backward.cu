extern "C" __global__ void ls_backward(
    const float* weights, const float* forward, const float* targets,
    float* backward, unsigned B, unsigned H, unsigned R, double ratio,
    LossKind loss_kind, unsigned* nonfinite) {
    unsigned b = blockIdx.x, t = threadIdx.x, lane = t % 32, warp = t / 32;
    const float* a = forward + (unsigned long long)b * forward_stride(H);
    Layout l(H, R, forward_bucket(a, H));
    const float* y = a + 3 * H; const float* z = y + 16; const float* u = z + 30;
    float* da = backward + (unsigned long long)b * (2 * H + 49);
    float* dy = da + 2 * H; float* du = dy + 16; float* gy = du + 32;
    __shared__ float dz[30];
    if (!t) {
        double sigma = sigmoid(ratio * (double)u[35]);
        double difference = sigma - targets[b];
        double grad = loss_kind == LossKind::Mse
            ? 2.0 / B * difference * sigma * (1.0 - sigma)
            : difference / B;
        *gy = (float)(grad * ratio);
        if (!isfinite(*gy)) atomicOr(nonfinite, 1u);
    }
    __syncthreads();
    if (t < 32) du[t] = *gy * weights[l.w3 + t] * deriv(u[t]);
    __syncthreads();
    for (unsigned j = warp; j < 30; j += 4) {
        float sum = warp_sum(du[lane] * weights[l.w2 + lane * 30 + j]);
        if (!lane) dz[j] = sum;
    }
    __syncthreads();
    if (t < 16) dy[t] = t == 15 ? *gy :
        dz[t] * (2.0f * (127.0f / 128.0f) * y[t] * deriv((127.0f / 128.0f) * y[t] * y[t]))
        + dz[t + 15] * deriv(y[t]);
    __syncthreads();
    for (unsigned j = t; j < H; j += 128) {
        float sum = 0;
        for (unsigned k = 0; k < 16; ++k)
            sum += dy[k] * (weights[l.w1 + k * H + j] + weights[l.ws + k * H + j]);
        unsigned base = (j / (H / 2)) * H + j % (H / 2);
        da[base] = sum * (127.0f / 128.0f) * clip(a[base + H / 2]) * deriv(a[base]);
        da[base + H / 2] = sum * (127.0f / 128.0f) * clip(a[base]) * deriv(a[base + H / 2]);
        if (!isfinite(da[base]) || !isfinite(da[base + H / 2])) atomicOr(nonfinite, 1u);
    }
    if (t < 16 && !isfinite(dy[t])) atomicOr(nonfinite, 1u);
    if (t < 32 && !isfinite(du[t])) atomicOr(nonfinite, 1u);
}

// Each warp reads adjacent columns and sums one contiguous group of positions.
// All lanes reach the barriers, including those for out-of-range columns.
__device__ double ls_column_sum(double value, double* scratch) {
    unsigned t = threadIdx.x, warp = t / 32;
    scratch[t] = value;
    __syncthreads();
    if (warp < 2) scratch[t] += scratch[t + 64];
    __syncthreads();
    if (!warp) scratch[t] += scratch[t + 32];
    __syncthreads();
    return scratch[t % 32];
}

__device__ unsigned l1_columns(unsigned H) { return 16 * H + 16; }
__device__ unsigned bucket_columns(unsigned H) { return l1_columns(H) + 960 + 32 + 32 + 1; }

// Columns: FT bias, shared L1 weights and bias, then one dense head per bucket.
// Each block reduces 128 positions for up to 32 columns. Shared L1 receives all
// positions; each bucket's head receives only positions assigned to it.
extern "C" __global__ void ls_head_partials(
    const float* forward, const float* backward, double* partials,
    unsigned B, unsigned H, unsigned columns) {
    unsigned lane = threadIdx.x % 32, warp = threadIdx.x / 32;
    unsigned column = blockIdx.x * 32 + lane;
    unsigned begin = blockIdx.y * 128 + warp * 32;
    __shared__ double scratch[128];
    double value = 0;
    if (column < columns) {
        bool ft_bias = column < H / 2;
        unsigned dense_column = ft_bias ? 0 : column - H / 2;
        bool bucketed = dense_column >= l1_columns(H);
        unsigned bucket = 0;
        if (bucketed) {
            dense_column -= l1_columns(H);
            bucket = dense_column / bucket_columns(H);
            dense_column %= bucket_columns(H);
        }
        for (unsigned b = begin; b < min(begin + 32, B); ++b) {
            const float* a = forward + (unsigned long long)b * forward_stride(H);
            if (bucketed && forward_bucket(a, H) != bucket) continue;
            const float* da = backward + (unsigned long long)b * (2 * H + 49);
            if (ft_bias) {
                unsigned c = column;
                value += (double)da[c] + da[c + H / 2] + da[c + H] + da[c + 3 * H / 2];
            } else {
                unsigned c = dense_column;
                const float* product = a + 2 * H; const float* z = product + H + 16;
                const float* u = z + 30;
                const float* dy = da + 2 * H; const float* du = dy + 16; float gy = du[32];
                if (c < 16 * H) value += (double)(dy[c / H] * product[c % H]);
                else if ((c -= 16 * H) < 16) value += (double)dy[c];
                else if ((c -= 16) < 960) value += (double)(du[c / 30] * z[c % 30]);
                else if ((c -= 960) < 32) value += (double)du[c];
                else if ((c -= 32) < 32) value += (double)(gy * clip(u[c]));
                else value += (double)gy;
            }
        }
    }
    double sum = ls_column_sum(value, scratch);
    if (!warp && column < columns)
        partials[(unsigned long long)blockIdx.y * columns + column] = sum;
}

extern "C" __global__ void ls_head_reduce(
    const double* partials, float* gradients, unsigned blocks,
    unsigned H, unsigned R, unsigned columns, unsigned* nonfinite) {
    unsigned c = blockIdx.x;
    __shared__ double scratch[128];
    double sum = 0;
    for (unsigned b = threadIdx.x; b < blocks; b += 128) sum += partials[b * columns + c];
    sum = block_sum(sum, scratch);
    if (threadIdx.x) return;
    float value = (float)sum;
    if (!isfinite(value)) atomicOr(nonfinite, 1u);
    if (c < H / 2) {
        gradients[R * H + c] = value;
        return;
    }
    c -= H / 2;
    if (c < l1_columns(H)) {
        Layout l(H, R, 0);
        gradients[c < 16 * H ? l.ws + c : l.bs + c - 16 * H] = value;
        return;
    }
    c -= l1_columns(H);
    Layout l(H, R, c / bucket_columns(H));
    c %= bucket_columns(H);
    if (c < 16 * H) gradients[l.w1 + c] = value;
    else if ((c -= 16 * H) < 16) gradients[l.b1 + c] = value;
    else if ((c -= 16) < 960) gradients[l.w2 + c] = value;
    else if ((c -= 960) < 32) gradients[l.b2 + c] = value;
    else if ((c -= 32) < 32) gradients[l.w3 + c] = value;
    else gradients[l.b3] = value;
}

// In each segment, adjacent lanes read adjacent units of the same occurrence.
// Store the unit sums as f64 partials for the final row reduction.
extern "C" __global__ void ls_sparse_partials(
    const unsigned* offsets, const unsigned* entries, const float* forward,
    const float* backward, double* partials, unsigned H) {
    unsigned s = blockIdx.x, t = threadIdx.x;
    unsigned begin = offsets[s], end = offsets[s + 1];
    double* partial = partials + (unsigned long long)s * (H + LS_BUCKETS);
    // H = 256: each thread owns one unit in each half. Rotation swaps the halves.
    unsigned low = t, high = t + H / 2;
    float sum_low = 0, sum_high = 0;
    for (unsigned e = begin; e < end; ++e) {
        unsigned word = entries[e], b = word >> 10, v = (word >> 9) & 1;
        const float* d = backward + (unsigned long long)b * (2 * H + 49) + v * H;
        bool rotated = word & 1;
        sum_low += d[rotated ? high : low];
        sum_high += d[rotated ? low : high];
    }
    partial[low] = (double)sum_low;
    partial[high] = (double)sum_high;

    // PSQT keeps its fixed f64 warp reduction for each bucket.
    if (t < 32) {
        double sums[LS_BUCKETS] = {};
        for (unsigned e = begin + t; e < end; e += 32) {
            unsigned word = entries[e], b = word >> 10, v = (word >> 9) & 1;
            const float* a = forward + (unsigned long long)b * forward_stride(H);
            const float* d = backward + (unsigned long long)b * (2 * H + 49);
            sums[forward_bucket(a, H)] += (double)((v ? -0.5f : 0.5f) * d[2 * H + 48]);
        }
        for (unsigned bucket = 0; bucket < LS_BUCKETS; ++bucket) {
            double sum = sums[bucket];
            for (unsigned distance = 16; distance; distance /= 2)
                sum += __shfl_down_sync(0xffffffffu, sum, distance);
            if (!t) partial[H + bucket] = sum;
        }
    }
}

extern "C" __global__ void ls_sparse_reduce(
    const unsigned* starts, const double* partials, float* gradients,
    unsigned H, unsigned R, unsigned* nonfinite) {
    unsigned row = blockIdx.x;
    Layout l(H, R, 0);
    unsigned begin = 0, end = 0;
    if (row + 1 < R) {
        begin = starts[row];
        end = starts[row + 1];
    }
    for (unsigned j = threadIdx.x; j < H + LS_BUCKETS; j += 128) {
        double sum = 0;
        for (unsigned s = begin; s < end; ++s)
            sum += partials[(unsigned long long)s * (H + LS_BUCKETS) + j];
        float value = (float)sum;
        if (!isfinite(value)) atomicOr(nonfinite, 1u);
        gradients[j < H ? row * H + j : l.ps + row * LS_BUCKETS + j - H] = value;
    }
}
