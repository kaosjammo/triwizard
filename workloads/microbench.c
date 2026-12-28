// Deterministic, unsigned arithmetic. No CRT, timer or input in the loop.
#include <stdint.h>
#include <emmintrin.h>
#ifdef _WIN32
#include <windows.h>
#else
#include <stdio.h>
#endif

static uint32_t mix(uint32_t x) { return (x ^ (x >> 13)) * 0x85ebca6bu; }
static uint32_t rotate(uint32_t x) { return ((x << 9) | (x >> 23)) + 0x9e3779b9u; }
static uint32_t (*volatile steps[])(uint32_t) = { mix, rotate };

static uint32_t benchmark(void) {
    uint32_t x = 12345, lanes[4];
    __m128i v = _mm_set_epi32(2, 3, 5, 7);
    for (uint32_t i = 0; i < 2000000; ++i) {
        x = steps[x & 1](x + i);
        if (x & 0x1000) x ^= rotate(i);
        else x += mix(i);
        v = _mm_add_epi32(v, _mm_set1_epi32((int)x));
        v = _mm_xor_si128(_mm_shuffle_epi32(v, 0x39), _mm_srli_epi32(v, 7));
    }
    _mm_storeu_si128((__m128i *)lanes, v);
    return x ^ lanes[0] ^ (lanes[1] + 3 * lanes[2]) ^ lanes[3];
}

#ifdef _WIN32
void entry(void) {
    char line[] = "TRIWIZARD 00000000\n";
    uint32_t x = benchmark();
    for (int i = 17; i >= 10; --i, x >>= 4) line[i] = "0123456789abcdef"[x & 15];
    DWORD n;
    ExitProcess(!WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), line, sizeof(line)-1, &n, NULL));
}
#else
int main(void) { printf("TRIWIZARD %08x\n", benchmark()); }
#endif
