// Step constants are computed once in f64 on the host and rounded to f32.
// Element arithmetic matches the Simple CPU reference, without fused products.
static __device__ __forceinline__ void adamw_element(
    float* weights, const float* gradients, float* moment, float* variance,
    unsigned i, float limit, unsigned bounded,
    float correction1, float correction2, float lr, float decay,
    unsigned* nonfinite) {
    float g = gradients[i], m = moment[i], v = variance[i];
    float value = weights[i] * decay;
    m += (g - m) * 0.1f;
    v = v * 0.999f + (g * g) * 0.001f;
    value -= lr * (m / correction1) / (sqrtf(v / correction2) + 1e-8f);
    if (!isfinite(g) || !isfinite(value) || !isfinite(m) || !isfinite(v)) {
        atomicOr(nonfinite, 2u);
        return;
    }
    weights[i] = bounded ? fminf(limit, fmaxf(-limit, value)) : value;
    moment[i] = m;
    variance[i] = v;
}

extern "C" __global__ void simple_adamw(
    float* weights, const float* gradients, float* moment, float* variance,
    unsigned offset, unsigned count, unsigned bounded,
    float limit, float correction1, float correction2, float lr, float decay,
    unsigned* nonfinite) {
    unsigned j = blockIdx.x * 128 + threadIdx.x;
    if (j >= count) return;
    adamw_element(weights, gradients, moment, variance, offset + j, limit, bounded,
                  correction1, correction2, lr, decay, nonfinite);
}

// A block strides over only the populated row IDs, with coalesced columns
// inside each row. There is no count transfer or scan over unmarked elements.
extern "C" __global__ void simple_marked_adamw(
    float* weights, const float* gradients, float* moment, float* variance,
    const unsigned* update_rows, const unsigned* update_count, unsigned H,
    float limit, float correction1, float correction2, float lr, float decay,
    unsigned* nonfinite) {
    unsigned rows = *update_count;
    for (unsigned k = blockIdx.x; k < rows; k += gridDim.x) {
        unsigned offset = update_rows[k] * H;
        for (unsigned j = threadIdx.x; j < H; j += 128)
            adamw_element(weights, gradients, moment, variance, offset + j, limit, 1,
                          correction1, correction2, lr, decay, nonfinite);
    }
}
