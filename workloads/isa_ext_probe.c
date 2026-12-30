// ISA extension benchmark & compatibility probe (SSE4.2/BMI1/BMI2 and AVX2/FMA3).
#define _WIN32_WINNT 0x0601
#include <windows.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#if defined(__x86_64__)
#include <immintrin.h>
#endif

static inline uint64_t mix64(uint64_t x) {
    x ^= x >> 30; x *= 0xbf58476d1ce4e5b9ULL;
    x ^= x >> 27; x *= 0x94d049bb133111ebULL;
    return x ^ (x >> 31);
}

#if defined(TEST_AVX2) && defined(__x86_64__)
__attribute__((noinline))
static uint64_t run_isa_bench(void) {
    enum { N = 4096, PASSES = 2000 };
    static float a[N] __attribute__((aligned(32)));
    static float b[N] __attribute__((aligned(32)));
    static float c[N] __attribute__((aligned(32)));
    for (int i = 0; i < N; i++) {
        a[i] = (float)((i & 63) - 32) * 0.0625f;
        b[i] = (float)(((i * 7) & 63) - 32) * 0.03125f;
        c[i] = 0.25f;
    }
    __m256 scale = _mm256_set1_ps(0.99609375f);
    for (int p = 0; p < PASSES; p++) {
        for (int i = 0; i < N; i += 8) {
            __m256 va = _mm256_load_ps(&a[i]);
            __m256 vb = _mm256_load_ps(&b[i]);
            __m256 vc = _mm256_load_ps(&c[i]);
            vc = _mm256_fmadd_ps(va, vb, _mm256_mul_ps(vc, scale));
            _mm256_store_ps(&c[i], vc);
        }
    }
    uint64_t h = 0;
    for (int i = 0; i < N; i++) {
        int32_t q = (int32_t)(c[i] * 1024.0f);
        h = mix64(h ^ (uint64_t)(uint32_t)q);
    }
    return h;
}
#elif defined(TEST_SSE42_BMI) && defined(__x86_64__)
__attribute__((noinline))
static uint64_t run_isa_bench(void) {
    enum { N = 65536, PASSES = 120 };
    static uint64_t buf[N];
    uint64_t s = 0x123456789abcdef0ULL;
    for (int i = 0; i < N; i++) { s = mix64(s + (uint64_t)i); buf[i] = s; }
    uint64_t crc = 0, bits = 0;
    for (int p = 0; p < PASSES; p++) {
        for (int i = 0; i < N; i++) {
            uint64_t v = buf[i];
            crc = _mm_crc32_u64(crc, v);
            bits += (uint64_t)__builtin_popcountll(v) + (uint64_t)_tzcnt_u64(v | 1ULL);
            bits ^= _bextr_u64(v, 5, 19) ^ _blsr_u64(v);
        }
    }
    // Also exercise SSE4.1 PMULLD + PSHUFB + BLENDV
    __m128i acc = _mm_set_epi32(1, 2, 3, 4);
    __m128i shuf = _mm_set_epi8(15,14,13,12, 3,2,1,0, 11,10,9,8, 7,6,5,4);
    __m128i mul = _mm_set1_epi32(0x45d9f3b);
    for (int i = 0; i < N * 4; i++) {
        __m128i x = _mm_loadu_si128((const __m128i *)&buf[i & (N - 2)]);
        acc = _mm_add_epi32(acc, _mm_mullo_epi32(_mm_shuffle_epi8(x, shuf), mul));
    }
    uint64_t lanes[2];
    memcpy(lanes, &acc, 16);
    return mix64(crc ^ bits ^ lanes[0] ^ lanes[1]);
}
#else
__attribute__((noinline))
static uint64_t run_isa_bench(void) { return 0; }
#endif

int main(void) {
    LARGE_INTEGER freq, t0, t1;
    QueryPerformanceFrequency(&freq);
    QueryPerformanceCounter(&t0);
    uint64_t crc = run_isa_bench();
    QueryPerformanceCounter(&t1);
    double ms = (double)(t1.QuadPart - t0.QuadPart) * 1000.0 / (double)freq.QuadPart;
#if defined(TEST_AVX2)
    const char *tag = "avx2_fma3";
#else
    const char *tag = "sse42_bmi2";
#endif
    printf("BENCH %s ms=%.3f crc=%016llx\n", tag, ms, (unsigned long long)crc);
    fflush(stdout);
    return 0;
}
