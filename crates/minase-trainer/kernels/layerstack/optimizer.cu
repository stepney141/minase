// All active elements update, including unobserved rows, as in CPU AdamW.
// The host computes the step constants in f64 and rounds them to f32.
// Update the moments first, then divide by the bias corrections and apply
// the learning rate over sqrtf(corrected_variance) + epsilon, all in f32.
// The host supplies Parameter::limit from the CPU reference. L1 and shared L1
// weights each use 127/128, so round(64 * their sum) stays within +/-127.
// Their biases retain 127/64. Unlike tatara, minase does not clip on export.
extern "C" __global__ void ls_adamw(
    float* weights, const float* gradients, float* moment, float* variance,
    unsigned offset, unsigned count, float limit, unsigned bounded,
    float correction1, float correction2, float lr, float decay,
    unsigned* nonfinite) {
    unsigned j = blockIdx.x * 128 + threadIdx.x;
    if (j >= count) return;
    unsigned i = offset + j;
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
