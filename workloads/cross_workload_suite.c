// Cross-workload HEX vs FEX vs Native ARM64 benchmark suite.
// Exercises scalar FP32/FP64, packed SSE2 FP32/INT, streaming & unaligned memory,
// pointer chasing, polymorphic indirect dispatch + deep call stacks (>64 RAS),
// integer crypto/bitops, legacy x87 (on x86-64), multithreaded compute,
// multithreaded lock/atomic contention, and large-code-footprint JIT warmup.
// Each workload emits a deterministic 64-bit checksum oracle and QPC compute time.

#define _WIN32_WINNT 0x0601
#include <windows.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>

typedef float    f32x4 __attribute__((vector_size(16)));
typedef int32_t  i32x4 __attribute__((vector_size(16)));
typedef uint32_t u32x4 __attribute__((vector_size(16)));
typedef uint16_t u16x8 __attribute__((vector_size(16)));
typedef uint8_t  u8x16 __attribute__((vector_size(16)));

static inline uint64_t mix64(uint64_t x) {
    x ^= x >> 30;
    x *= 0xbf58476d1ce4e5b9ULL;
    x ^= x >> 27;
    x *= 0x94d049bb133111ebULL;
    return x ^ (x >> 31);
}

static inline uint32_t f32_bits(float f) {
    uint32_t u;
    memcpy(&u, &f, 4);
    return u;
}

static inline uint64_t f64_bits(double d) {
    uint64_t u;
    memcpy(&u, &d, 8);
    return u;
}

static double qpc_ms(LARGE_INTEGER t0, LARGE_INTEGER t1, LARGE_INTEGER freq) {
    return (double)(t1.QuadPart - t0.QuadPart) * 1000.0 / (double)freq.QuadPart;
}

// 1. Scalar FP32 N-body gravity simulation (ADDSS/SUBSS/MULSS/DIVSS/SQRTSS/UCOMISS)
__attribute__((noinline))
static uint64_t bench_fp32_scalar_nbody(void) {
    enum { NB = 256, STEPS = 180 };
    static float px[NB], py[NB], pz[NB], vx[NB], vy[NB], vz[NB], mass[NB];
    uint64_t s = 0x123456789abcdef0ULL;
    for (int i = 0; i < NB; i++) {
        s = mix64(s + (uint64_t)i);
        px[i] = (float)((int)(s & 1023) - 512) * 0.0625f;
        py[i] = (float)((int)((s >> 10) & 1023) - 512) * 0.0625f;
        pz[i] = (float)((int)((s >> 20) & 1023) - 512) * 0.0625f;
        vx[i] = 0.0f; vy[i] = 0.0f; vz[i] = 0.0f;
        mass[i] = 0.5f + (float)((s >> 30) & 255) * (1.0f / 256.0f);
    }
    const float dt = 0.015625f;
    const float eps = 0.25f;
    for (int step = 0; step < STEPS; step++) {
        for (int i = 0; i < NB; i++) {
            float fx = 0.0f, fy = 0.0f, fz = 0.0f;
            float xi = px[i], yi = py[i], zi = pz[i];
#pragma clang loop vectorize(disable)
            for (int j = 0; j < NB; j++) {
                float dx = px[j] - xi;
                float dy = py[j] - yi;
                float dz = pz[j] - zi;
                float d2 = dx * dx + dy * dy + dz * dz + eps;
                float dist = sqrtf(d2);
                float inv = (dt * mass[j]) / (d2 * dist);
                fx += dx * inv;
                fy += dy * inv;
                fz += dz * inv;
            }
            vx[i] += fx;
            vy[i] += fy;
            vz[i] += fz;
        }
        for (int i = 0; i < NB; i++) {
            px[i] += vx[i] * dt;
            py[i] += vy[i] * dt;
            pz[i] += vz[i] * dt;
        }
    }
    double energy = 0.0;
    for (int i = 0; i < NB; i++) {
        energy += (double)px[i] * 1.0 + (double)py[i] * 2.0 + (double)pz[i] * 3.0;
    }
    // Quantize to 1e-3 so minor FMA/rounding differences don't false-fail while verifying math.
    int64_t q = (int64_t)llround(energy * 100.0);
    return (uint64_t)q;
}

// 2. Scalar FP64 dense matrix multiply (192x192, ADDSD/MULSD/MOVSD + XMM pressure)
__attribute__((noinline))
static uint64_t bench_fp64_scalar_matmul(void) {
    enum { N = 192 };
    static double A[N * N], B[N * N], C[N * N];
    uint64_t s = 0xfeedfacecafebeefULL;
    for (int i = 0; i < N * N; i++) {
        s = mix64(s + (uint64_t)i);
        A[i] = (double)((int)(s & 255) - 128) * 0.03125;
        B[i] = (double)((int)((s >> 8) & 255) - 128) * 0.03125;
        C[i] = 0.0;
    }
    for (int i = 0; i < N; i++) {
        for (int k = 0; k < N; k++) {
            double aik = A[i * N + k];
            double *ci = &C[i * N];
            const double *bk = &B[k * N];
#pragma clang loop vectorize(disable)
            for (int j = 0; j < N; j++) {
                ci[j] += aik * bk[j];
            }
        }
    }
    uint64_t h = 0x9e3779b97f4a7c15ULL;
    for (int i = 0; i < N * N; i += 7) {
        int64_t q = (int64_t)llround(C[i] * 64.0);
        h = mix64(h ^ (uint64_t)q);
    }
    return h;
}

// 3. Packed 4-wide SSE2 FP32 SIMD ray-sphere packet tracer (ADDPS/MULPS/SQRTPS/SHUFPS/CMPPS)
__attribute__((noinline))
static uint64_t bench_fp32_simd_raytrace(void) {
    enum { SPHERES = 48, W = 192, H = 192 };
    static float sx[SPHERES], sy[SPHERES], sz[SPHERES], sr2[SPHERES];
    uint64_t s = 0x55aa33cc77ee1122ULL;
    for (int i = 0; i < SPHERES; i++) {
        s = mix64(s + (uint64_t)i);
        sx[i] = (float)((int)(s & 255) - 128) * 0.05f;
        sy[i] = (float)((int)((s >> 8) & 255) - 128) * 0.05f;
        sz[i] = 4.0f + (float)((s >> 16) & 255) * 0.05f;
        float r = 0.35f + (float)((s >> 24) & 63) * 0.02f;
        sr2[i] = r * r;
    }
    uint64_t accum = 0;
    const f32x4 dx_off = { 0.0f, 1.0f / (float)W, 2.0f / (float)W, 3.0f / (float)W };
    const f32x4 zero = { 0.0f, 0.0f, 0.0f, 0.0f };
    const f32x4 far_t = { 1e9f, 1e9f, 1e9f, 1e9f };
    for (int y = 0; y < H; y++) {
        float fy = ((float)y / (float)H) * 2.0f - 1.0f;
        f32x4 dy = { fy, fy, fy, fy };
        for (int x = 0; x < W; x += 4) {
            float fx = ((float)x / (float)W) * 2.0f - 1.0f;
            f32x4 dx = (f32x4){ fx, fx, fx, fx } + dx_off;
            f32x4 dz = { 1.0f, 1.0f, 1.0f, 1.0f };
            f32x4 len2 = dx * dx + dy * dy + dz * dz;
            // Scalar-assisted 4-lane sqrt via element ops to force packed FP32 ops
            f32x4 inv_len = {
                1.0f / sqrtf(len2[0]), 1.0f / sqrtf(len2[1]),
                1.0f / sqrtf(len2[2]), 1.0f / sqrtf(len2[3])
            };
            dx = dx * inv_len;
            dy = dy * inv_len;
            dz = dz * inv_len;
            f32x4 best_t = far_t;
            f32x4 shade = zero;
            for (int k = 0; k < SPHERES; k++) {
                f32x4 cx = { sx[k], sx[k], sx[k], sx[k] };
                f32x4 cy = { sy[k], sy[k], sy[k], sy[k] };
                f32x4 cz = { sz[k], sz[k], sz[k], sz[k] };
                f32x4 r2 = { sr2[k], sr2[k], sr2[k], sr2[k] };
                f32x4 b = dx * cx + dy * cy + dz * cz;
                f32x4 c = cx * cx + cy * cy + cz * cz - r2;
                f32x4 disc = b * b - c;
                i32x4 hit = (disc > zero) & (b > zero);
                if (hit[0] | hit[1] | hit[2] | hit[3]) {
                    f32x4 dpos = {
                        disc[0] > 0.0f ? sqrtf(disc[0]) : 0.0f,
                        disc[1] > 0.0f ? sqrtf(disc[1]) : 0.0f,
                        disc[2] > 0.0f ? sqrtf(disc[2]) : 0.0f,
                        disc[3] > 0.0f ? sqrtf(disc[3]) : 0.0f
                    };
                    f32x4 t = b - dpos;
                    i32x4 closer = hit & (t > zero) & (t < best_t);
                    for (int lane = 0; lane < 4; lane++) {
                        if (closer[lane]) {
                            best_t[lane] = t[lane];
                            shade[lane] = (t[lane] * 0.125f) + (float)k * 0.01f;
                        }
                    }
                }
            }
            for (int lane = 0; lane < 4; lane++) {
                int32_t q = (int32_t)lroundf(shade[lane] * 256.0f);
                accum = mix64(accum ^ (uint64_t)(uint32_t)q);
            }
        }
    }
    return accum;
}

// 4. Packed integer SIMD 2D RGBA image filter + alpha blend (PUNPCK/PMULLW/PACKUSWB/PSHUFD)
__attribute__((noinline))
static uint64_t bench_int_simd_image(void) {
    enum { W = 256, H = 256, PASSES = 40 };
    static uint8_t src[W * H * 4], dst[W * H * 4];
    uint64_t s = 0xdeadbeef12345678ULL;
    for (int i = 0; i < W * H * 4; i += 8) {
        s = mix64(s + (uint64_t)i);
        memcpy(&src[i], &s, 8);
    }
    for (int p = 0; p < PASSES; p++) {
        for (int y = 1; y < H - 1; y++) {
            for (int x = 4; x < (W - 1) * 4; x += 16) {
                int idx = y * W * 4 + x;
                u8x16 c, l, r, u, d;
                memcpy(&c, &src[idx], 16);
                memcpy(&l, &src[idx - 4], 16);
                memcpy(&r, &src[idx + 4], 16);
                memcpy(&u, &src[idx - W * 4], 16);
                memcpy(&d, &src[idx + W * 4], 16);
                u16x8 lo_c, hi_c, lo_l, hi_l, lo_r, hi_r, lo_u, hi_u, lo_d, hi_d;
                for (int k = 0; k < 8; k++) {
                    lo_c[k] = c[k];     hi_c[k] = c[k + 8];
                    lo_l[k] = l[k];     hi_l[k] = l[k + 8];
                    lo_r[k] = r[k];     hi_r[k] = r[k + 8];
                    lo_u[k] = u[k];     hi_u[k] = u[k + 8];
                    lo_d[k] = d[k];     hi_d[k] = d[k + 8];
                }
                u16x8 lo = ((lo_c * 4) + lo_l + lo_r + lo_u + lo_d) >> 3;
                u16x8 hi = ((hi_c * 4) + hi_l + hi_r + hi_u + hi_d) >> 3;
                u8x16 out;
                for (int k = 0; k < 8; k++) {
                    out[k] = (uint8_t)lo[k];
                    out[k + 8] = (uint8_t)hi[k];
                }
                memcpy(&dst[idx], &out, 16);
            }
        }
        memcpy(src, dst, sizeof(src));
    }
    uint64_t h = 0x1122334455667788ULL;
    for (int i = 0; i < W * H * 4; i += 64) {
        uint64_t v;
        memcpy(&v, &dst[i], 8);
        h = mix64(h ^ v);
    }
    return h;
}

// 5. Streaming memory + intentionally unaligned 64-bit accesses (tests TSO & VEH tso_guard)
__attribute__((noinline))
static uint64_t bench_mem_stream_unaligned(void) {
    enum { SZ = 1 << 20, PASSES = 24 };
    static uint8_t buf_a[SZ + 32], buf_b[SZ + 32];
    for (int i = 0; i < SZ + 32; i++) buf_a[i] = (uint8_t)(i * 131 + 17);
    uint64_t acc = 0;
    for (int p = 0; p < PASSES; p++) {
        // Aligned bulk copy
        memcpy(buf_b, buf_a, SZ);
        // Unaligned 64-bit read/modify/write at +1, +3, +5 byte offsets
        int off = (p & 3) * 2 + 1;
#pragma clang loop vectorize(disable)
        for (int i = 0; i < SZ - 16; i += 8) {
            uint64_t v;
            memcpy(&v, &buf_b[i + off], 8);
            v = (v ^ 0x55aa55aa55aa55aaULL) + (uint64_t)p;
            memcpy(&buf_a[i + off], &v, 8);
            acc += v;
        }
    }
    return mix64(acc);
}

// 6. Random pointer chasing (4 MiB working set, latency & dependent-load TSO elision)
__attribute__((noinline))
static uint64_t bench_mem_ptr_chase(void) {
    enum { N = 1 << 19, STEPS = 12000000 }; // 524,288 * 8 B = 4 MiB
    static uint32_t next_idx[N];
    static uint32_t payload[N];
    // Generate single maximal cycle via Sattolo's algorithm
    for (uint32_t i = 0; i < N; i++) {
        next_idx[i] = i;
        payload[i] = (i * 2654435761U) ^ 0x9e3779b9U;
    }
    uint64_t s = 0xabcdef0123456789ULL;
    for (uint32_t i = N - 1; i > 0; i--) {
        s = mix64(s);
        uint32_t j = (uint32_t)(s % i);
        uint32_t t = next_idx[i];
        next_idx[i] = next_idx[j];
        next_idx[j] = t;
    }
    uint32_t cur = 0;
    uint64_t sum = 0;
    for (int i = 0; i < STEPS; i++) {
        cur = next_idx[cur];
        sum += payload[cur];
    }
    return mix64(sum ^ cur);
}

// 7. Polymorphic indirect calls + bytecode VM switch + deep recursion (>64 RAS cap)
typedef uint64_t (*vfn_t)(uint64_t, uint64_t);
__attribute__((noinline)) static uint64_t vf0(uint64_t a, uint64_t b) { return (a + b) ^ (a >> 3); }
__attribute__((noinline)) static uint64_t vf1(uint64_t a, uint64_t b) { return (a * 33ULL) + b; }
__attribute__((noinline)) static uint64_t vf2(uint64_t a, uint64_t b) { return ((a << 7) | (a >> 57)) ^ b; }
__attribute__((noinline)) static uint64_t vf3(uint64_t a, uint64_t b) { return (a - b) * 0x9e3779b1ULL; }
__attribute__((noinline)) static uint64_t vf4(uint64_t a, uint64_t b) { return (a ^ (b << 5)) + 17ULL; }
__attribute__((noinline)) static uint64_t vf5(uint64_t a, uint64_t b) { return ((a >> 11) ^ b) + (a & 0xffff); }
__attribute__((noinline)) static uint64_t vf6(uint64_t a, uint64_t b) { return (a + (b * 7ULL)) ^ 0x55555555ULL; }
__attribute__((noinline)) static uint64_t vf7(uint64_t a, uint64_t b) { return ((a << 13) | (a >> 51)) + b; }
static vfn_t volatile vtable[8] = { vf0, vf1, vf2, vf3, vf4, vf5, vf6, vf7 };

__attribute__((noinline))
static uint64_t deep_rec(int depth, uint64_t x) {
    if (depth <= 0) return x ^ 0x13579bdfULL;
    uint64_t r = deep_rec(depth - 1, x + (uint64_t)depth);
    return (r * 3ULL) ^ (uint64_t)depth;
}

__attribute__((noinline))
static uint64_t bench_branch_vtable_vm(void) {
    enum { OPS = 4000000 };
    static uint8_t code[4096];
    uint64_t s = 0x3141592653589793ULL;
    for (int i = 0; i < 4096; i++) {
        s = mix64(s);
        code[i] = (uint8_t)(s & 15);
    }
    uint64_t acc = 0x12345678ULL, r1 = 7, r2 = 13;
    for (int i = 0; i < OPS; i++) {
        uint8_t op = code[i & 4095];
        switch (op) {
            case 0: acc += r1; break;
            case 1: acc ^= r2; break;
            case 2: r1 = (r1 << 3) | (r1 >> 61); break;
            case 3: r2 = r2 * 6364136223846793005ULL + 1ULL; break;
            case 4: acc = vtable[acc & 7](acc, r1); break;
            case 5: acc = vtable[(acc >> 3) & 7](r2, acc); break;
            case 6: if (acc & 1) r1 += acc; else r2 ^= acc; break;
            case 7: acc -= (r1 >> 2); break;
            case 8: r1 ^= (r2 >> 5); break;
            case 9: acc = vtable[(r1 ^ r2) & 7](acc, r2); break;
            case 10: acc = (acc >> 1) ^ ((acc & 1) ? 0x800000000000000dULL : 0ULL); break;
            case 11: r2 += (acc & 255); break;
            case 12: acc += (r1 ^ r2); break;
            case 13: r1 -= (r2 & 1023); break;
            case 14: acc = vtable[(i + (int)acc) & 7](acc, (uint64_t)i); break;
            default: r2 ^= (acc << 7); break;
        }
    }
    // Deep recursion of depth 96 (> 64-entry Hardware RAS cap) x 20,000 times
    for (int i = 0; i < 20000; i++) {
        acc ^= deep_rec(96, acc + (uint64_t)i);
    }
    return mix64(acc ^ r1 ^ r2);
}

// 8. Bit-heavy integer crypto (SHA-256 + ChaCha20 quarter-rounds)
static inline uint32_t ror32(uint32_t x, unsigned n) { return (x >> n) | (x << (32 - n)); }
static inline uint32_t rol32(uint32_t x, unsigned n) { return (x << n) | (x >> (32 - n)); }

__attribute__((noinline))
static uint64_t bench_int_crypto_hash(void) {
    static const uint32_t K[64] = {
        0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,
        0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,
        0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,
        0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,
        0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,
        0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,
        0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,
        0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2
    };
    uint32_t H[8] = {
        0x6a09e667,0xbb67ae85,0x3c6ef372,0xa54ff53a,
        0x510e527f,0x9b05688c,0x1f83d9ab,0x5be0cd19
    };
    uint32_t w[64];
    for (int blk = 0; blk < 35000; blk++) {
        for (int i = 0; i < 16; i++) w[i] = H[i & 7] ^ (uint32_t)(blk * 16 + i) * 0x9e3779b9U;
        for (int i = 16; i < 64; i++) {
            uint32_t s0 = ror32(w[i - 15], 7) ^ ror32(w[i - 15], 18) ^ (w[i - 15] >> 3);
            uint32_t s1 = ror32(w[i - 2], 17) ^ ror32(w[i - 2], 19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16] + s0 + w[i - 7] + s1;
        }
        uint32_t a = H[0], b = H[1], c = H[2], d = H[3], e = H[4], f = H[5], g = H[6], h = H[7];
        for (int i = 0; i < 64; i++) {
            uint32_t S1 = ror32(e, 6) ^ ror32(e, 11) ^ ror32(e, 25);
            uint32_t ch = (e & f) ^ ((~e) & g);
            uint32_t t1 = h + S1 + ch + K[i] + w[i];
            uint32_t S0 = ror32(a, 2) ^ ror32(a, 13) ^ ror32(a, 22);
            uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
            uint32_t t2 = S0 + maj;
            h = g; g = f; f = e; e = d + t1;
            d = c; c = b; b = a; a = t1 + t2;
        }
        H[0] += a; H[1] += b; H[2] += c; H[3] += d;
        H[4] += e; H[5] += f; H[6] += g; H[7] += h;
    }
    // Also ChaCha20 state mixing
    uint32_t st[16];
    for (int i = 0; i < 16; i++) st[i] = H[i & 7] ^ (uint32_t)i * 0x61707865U;
    #define QR(a, b, c, d) do { \
        a += b; d ^= a; d = rol32(d, 16); \
        c += d; b ^= c; b = rol32(b, 12); \
        a += b; d ^= a; d = rol32(d, 8);  \
        c += d; b ^= c; b = rol32(b, 7);  \
    } while (0)
    for (int r = 0; r < 120000; r++) {
        QR(st[0], st[4], st[8],  st[12]);
        QR(st[1], st[5], st[9],  st[13]);
        QR(st[2], st[6], st[10], st[14]);
        QR(st[3], st[7], st[11], st[15]);
        QR(st[0], st[5], st[10], st[15]);
        QR(st[1], st[6], st[11], st[12]);
        QR(st[2], st[7], st[8],  st[13]);
        QR(st[3], st[4], st[9],  st[14]);
    }
    uint64_t out = 0;
    for (int i = 0; i < 16; i++) out = mix64(out ^ st[i]);
    return out;
}

// 9. Legacy x87 FPU math (inline x87 on x86-64, IEEE double reference on ARM64)
__attribute__((noinline))
static uint64_t bench_x87_legacy_fp(void) {
    double acc = 1.25;
    double step = 0.0001220703125; // exact power-of-two 2^-13
#if defined(__x86_64__)
    for (int i = 0; i < 400000; i++) {
        double out;
        __asm__ volatile(
            "fldl %1\n\t"
            "fldl %2\n\t"
            "faddp %%st(0), %%st(1)\n\t"
            "fld %%st(0)\n\t"
            "fmulp %%st(0), %%st(1)\n\t"
            "fsqrt\n\t"
            "fstpl %0\n\t"
            : "=m"(out)
            : "m"(acc), "m"(step)
            : "st"
        );
        acc = out;
        if (acc > 100.0) acc -= 50.0;
    }
#else
    for (int i = 0; i < 400000; i++) {
        double t = acc + step;
        acc = sqrt(t * t);
        if (acc > 100.0) acc -= 50.0;
    }
#endif
    return (uint64_t)(int64_t)llround(acc * 10000.0);
}

// 10. Multithreaded parallel compute (4 threads: integer + FP mix)
typedef struct {
    int tid;
    uint64_t result;
} mt_work_t;

static DWORD WINAPI mt_compute_worker(LPVOID arg) {
    mt_work_t *w = (mt_work_t *)arg;
    uint64_t x = 0x9e3779b97f4a7c15ULL ^ (uint64_t)(w->tid + 1) * 0x100000001b3ULL;
    double d = 1.0 + (double)w->tid * 0.25;
    for (int i = 0; i < 1500000; i++) {
        x = ((x << 13) | (x >> 51)) ^ (x * 0x2545f4914f6cdd1dULL);
        x += (uint64_t)i;
        if ((i & 31) == 0) {
            d = d * 1.00000011920928955 + 0.00006103515625;
            if (d > 64.0) d -= 32.0;
        }
    }
    w->result = mix64(x ^ (uint64_t)(int64_t)llround(d * 1024.0));
    return 0;
}

__attribute__((noinline))
static uint64_t bench_mt_parallel_compute(void) {
    enum { T = 4 };
    HANDLE threads[T];
    mt_work_t work[T];
    for (int i = 0; i < T; i++) {
        work[i].tid = i;
        work[i].result = 0;
        threads[i] = CreateThread(NULL, 0, mt_compute_worker, &work[i], 0, NULL);
    }
    WaitForMultipleObjects(T, threads, TRUE, INFINITE);
    uint64_t total = 0;
    for (int i = 0; i < T; i++) {
        CloseHandle(threads[i]);
        total ^= mix64(work[i].result + (uint64_t)i);
    }
    return total;
}

// 11. Multithreaded lock & atomic contention (4 threads: LOCK XADD, LOCK CMPXCHG, SRWLOCK)
static volatile LONG64 g_atomic_counter = 0;
static volatile LONG64 g_cas_counter = 0;
static SRWLOCK g_srw_lock = SRWLOCK_INIT;
static uint64_t g_locked_sum = 0;

static DWORD WINAPI mt_lock_worker(LPVOID arg) {
    int tid = (int)(intptr_t)arg;
    for (int i = 0; i < 150000; i++) {
        InterlockedIncrement64(&g_atomic_counter);
        LONG64 oldv, newv;
        do {
            oldv = g_cas_counter;
            newv = oldv + 1;
        } while (InterlockedCompareExchange64(&g_cas_counter, newv, oldv) != oldv);
        if ((i & 31) == 0) {
            AcquireSRWLockExclusive(&g_srw_lock);
            g_locked_sum += (uint64_t)(tid + 1);
            ReleaseSRWLockExclusive(&g_srw_lock);
        }
    }
    return 0;
}

__attribute__((noinline))
static uint64_t bench_mt_lock_contention(void) {
    enum { T = 4 };
    g_atomic_counter = 0;
    g_cas_counter = 0;
    g_locked_sum = 0;
    HANDLE threads[T];
    for (int i = 0; i < T; i++) {
        threads[i] = CreateThread(NULL, 0, mt_lock_worker, (LPVOID)(intptr_t)i, 0, NULL);
    }
    WaitForMultipleObjects(T, threads, TRUE, INFINITE);
    for (int i = 0; i < T; i++) CloseHandle(threads[i]);
    // Expected: atomic=600000, cas=600000, locked_sum=(1+2+3+4)*4688=46880
    return mix64((uint64_t)g_atomic_counter ^ ((uint64_t)g_cas_counter << 20) ^ g_locked_sum);
}

// 12. Large code-footprint JIT warmup storm (256 distinct non-inlined functions)
#define DEF_JIT_FN(N) \
__attribute__((noinline)) static uint64_t jit_fn_##N(uint64_t x) { \
    uint64_t a = x ^ (0x9e3779b97f4a7c15ULL + (N)); \
    uint64_t b = (a << (((N) & 15) + 1)) | (a >> (63 - ((N) & 15))); \
    uint64_t c = (b + ((uint64_t)(N) * 0x517cc1b727220a95ULL)) ^ (a >> 7); \
    if ((c & 3) == 0) c += b ^ (N); \
    else if ((c & 3) == 1) c ^= (b >> 5) + (N); \
    else if ((c & 3) == 2) c = c * 3ULL + (a & 255); \
    else c -= (b & 4095); \
    return c ^ (c >> 17) ^ ((uint64_t)(N) << 24); \
}

#define DEF_JIT_8(B) \
    DEF_JIT_FN(B##0) DEF_JIT_FN(B##1) DEF_JIT_FN(B##2) DEF_JIT_FN(B##3) \
    DEF_JIT_FN(B##4) DEF_JIT_FN(B##5) DEF_JIT_FN(B##6) DEF_JIT_FN(B##7)

#define DEF_JIT_64(P) \
    DEF_JIT_8(P##0) DEF_JIT_8(P##1) DEF_JIT_8(P##2) DEF_JIT_8(P##3) \
    DEF_JIT_8(P##4) DEF_JIT_8(P##5) DEF_JIT_8(P##6) DEF_JIT_8(P##7)

DEF_JIT_64(1)
DEF_JIT_64(2)
DEF_JIT_64(3)
DEF_JIT_64(4)

typedef uint64_t (*jit_fn_t)(uint64_t);
#define REF_JIT_8(B) jit_fn_##B##0, jit_fn_##B##1, jit_fn_##B##2, jit_fn_##B##3, jit_fn_##B##4, jit_fn_##B##5, jit_fn_##B##6, jit_fn_##B##7,
#define REF_JIT_64(P) REF_JIT_8(P##0) REF_JIT_8(P##1) REF_JIT_8(P##2) REF_JIT_8(P##3) REF_JIT_8(P##4) REF_JIT_8(P##5) REF_JIT_8(P##6) REF_JIT_8(P##7)

static jit_fn_t volatile jit_fns[256] = {
    REF_JIT_64(1) REF_JIT_64(2) REF_JIT_64(3) REF_JIT_64(4)
};

__attribute__((noinline))
static uint64_t bench_jit_footprint(void) {
    uint64_t acc = 0x4242424242424242ULL;
    for (int round = 0; round < 2000; round++) {
        for (int i = 0; i < 256; i++) {
            int idx = (i * 37 + round * 13) & 255;
            acc = jit_fns[idx](acc + (uint64_t)round);
        }
    }
    return mix64(acc);
}

typedef struct {
    const char *name;
    uint64_t (*fn)(void);
} workload_t;

static const workload_t WORKLOADS[] = {
    { "fp32_scalar_nbody",     bench_fp32_scalar_nbody },
    { "fp64_scalar_matmul",    bench_fp64_scalar_matmul },
    { "fp32_simd_raytrace",    bench_fp32_simd_raytrace },
    { "int_simd_image",        bench_int_simd_image },
    { "mem_stream_unaligned",  bench_mem_stream_unaligned },
    { "mem_ptr_chase",         bench_mem_ptr_chase },
    { "branch_vtable_vm",      bench_branch_vtable_vm },
    { "int_crypto_hash",       bench_int_crypto_hash },
    { "x87_legacy_fp",         bench_x87_legacy_fp },
    { "mt_parallel_compute",   bench_mt_parallel_compute },
    { "mt_lock_contention",    bench_mt_lock_contention },
    { "jit_footprint",         bench_jit_footprint },
};

int main(int argc, char **argv) {
    const char *filter = (argc > 1) ? argv[1] : NULL;
    LARGE_INTEGER freq, t0, t1;
    QueryPerformanceFrequency(&freq);
    int n = (int)(sizeof(WORKLOADS) / sizeof(WORKLOADS[0]));
    for (int i = 0; i < n; i++) {
        if (filter && strcmp(filter, WORKLOADS[i].name) != 0 && strcmp(filter, "all") != 0)
            continue;
        QueryPerformanceCounter(&t0);
        uint64_t crc = WORKLOADS[i].fn();
        QueryPerformanceCounter(&t1);
        printf("BENCH %s ms=%.3f crc=%016llx\n",
               WORKLOADS[i].name, qpc_ms(t0, t1, freq), (unsigned long long)crc);
        fflush(stdout);
    }
    return 0;
}
