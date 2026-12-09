extern "C" __global__ void ls_backward(
    const float* weights, const float* forward, const float* targets,
    float* backward, unsigned B, unsigned H, unsigned R, double ratio,
    LossKind loss_kind, unsigned* nonfinite) {
    unsigned b = blockIdx.x, t = threadIdx.x, lane = t % 32, warp = t / 32;
    Layout l(H, R);
    const unsigned half = H / 2, quarter = H / 4;
    const unsigned y_offset = 2 * H + half;
    const float* a = forward + (unsigned long long)b * (y_offset + 82);
    const float* y = a + y_offset; const float* z = y + 16; const float* u = z + 30;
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
        dz[t] * (2.0f * ALPHA * y[t] * deriv(ALPHA * y[t] * y[t]))
        + dz[t + 15] * deriv(y[t]);
    __syncthreads();
    // Each folded input contributes gradients to both mirror-related pairs.
    float dp = 0;
    for (unsigned k = 0; k < 16; ++k)
        dp += dy[k] * (weights[l.w1 + k * half + t] + weights[l.ws + k * half + t]);
    float grad = ALPHA * dp;
    unsigned base = (t / quarter) * H + t % quarter;
    for (unsigned pair = 0; pair < 2; ++pair) {
        unsigned lo = base + pair * half, hi = lo + quarter;
        da[lo] = grad * clip(a[hi]) * deriv(a[lo]);
        da[hi] = grad * clip(a[lo]) * deriv(a[hi]);
        if (!isfinite(da[lo]) || !isfinite(da[hi])) atomicOr(nonfinite, 1u);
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

// Columns: FT bias H/2, L1 16*(H/2)+16, L2 960+32, L3 32+1.
// Shared L1 is copied only at final reduction. Each block reduces 128 positions
// for up to 32 columns, without a [B,16,H/2] tensor.
extern "C" __global__ void ls_head_partials(
    const float* forward, const float* backward, double* partials,
    unsigned B, unsigned H, unsigned columns) {
    unsigned lane = threadIdx.x % 32, warp = threadIdx.x / 32;
    unsigned column = blockIdx.x * 32 + lane;
    unsigned begin = blockIdx.y * 128 + warp * 32;
    const unsigned half = H / 2, y_offset = 2 * H + half;
    __shared__ double scratch[128];
    double value = 0;
    if (column < columns) {
        for (unsigned b = begin; b < min(begin + 32, B); ++b) {
            unsigned c = column;
            const float* a = forward + (unsigned long long)b * (y_offset + 82);
            const float* product = a + 2 * H; const float* z = a + y_offset + 16;
            const float* u = z + 30;
            const float* da = backward + (unsigned long long)b * (2 * H + 49);
            const float* dy = da + 2 * H; const float* du = dy + 16; float gy = du[32];
            if (c < half) value += (double)da[c] + da[c + half] + da[c + H] + da[c + H + half];
            else {
                c -= half;
                if (c < 16 * half) value += (double)(dy[c / half] * product[c % half]);
                else if ((c -= 16 * half) < 16) value += (double)dy[c];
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
    Layout l(H, R);
    const unsigned half = H / 2;
    if (c < half) gradients[l.ftb + c] = value;
    else {
        c -= half;
        if (c < 16 * half) { gradients[l.w1 + c] = value; gradients[l.ws + c] = value; }
        else if ((c -= 16 * half) < 16) { gradients[l.b1 + c] = value; gradients[l.bs + c] = value; }
        else gradients[l.w2 + c - 16] = value;
    }
}

// In each segment, adjacent lanes read adjacent units of the same occurrence.
// Store the unit sums as f64 partials for the final row reduction.
extern "C" __global__ void ls_sparse_partials(
    const unsigned* offsets, const unsigned* entries, const float* backward,
    double* partials, unsigned H, unsigned p) {
    unsigned s = blockIdx.x, t = threadIdx.x;
    unsigned begin = offsets[s], end = offsets[s + 1];
    double* partial = partials + (unsigned long long)s * (H + 1);
    // H = 256: each thread owns one unit in each half. Rotation swaps the halves.
    unsigned low = t, high = t + H / 2;
    float sum_low = 0, sum_high = 0;
    for (unsigned e = begin; e < end; ++e) {
        unsigned word = entries[e], b = word >> 10, v = (word >> 9) & 1;
        const float* d = backward + (unsigned long long)b * (2 * H + 49) + v * H;
        bool rotated = p && (word & 1);
        sum_low += d[rotated ? high : low];
        sum_high += d[rotated ? low : high];
    }
    partial[low] = (double)sum_low;
    partial[high] = (double)sum_high;

    // PSQT keeps its fixed f64 warp reduction.
    if (t < 32) {
        double sum = 0;
        for (unsigned e = begin + t; e < end; e += 32) {
            unsigned word = entries[e], b = word >> 10, v = (word >> 9) & 1;
            const float* d = backward + (unsigned long long)b * (2 * H + 49);
            sum += (double)((v ? -0.5f : 0.5f) * d[2 * H + 48]);
        }
        for (unsigned distance = 16; distance; distance /= 2)
            sum += __shfl_down_sync(0xffffffffu, sum, distance);
        if (!t) partial[H] = sum;
    }
}

extern "C" __global__ void ls_sparse_reduce(
    const unsigned* starts, const double* partials, float* gradients,
    unsigned H, unsigned R, unsigned* nonfinite) {
    unsigned row = blockIdx.x;
    Layout l(H, R);
    unsigned begin = 0, end = 0;
    if (row + 1 < R) {
        begin = starts[row];
        end = starts[row + 1];
    }
    for (unsigned j = threadIdx.x; j <= H; j += 128) {
        double sum = 0;
        for (unsigned s = begin; s < end; ++s)
            sum += partials[(unsigned long long)s * (H + 1) + j];
        float value = (float)sum;
        if (!isfinite(value)) atomicOr(nonfinite, 1u);
        gradients[j == H ? l.ps + row : row * H + j] = value;
    }
}
