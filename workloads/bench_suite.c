// Fixed input, unsigned wraparound and no CRT. Each pass sorts 64 KiB of keys,
// searches them through an indirect index, then encodes a repeated byte stream.
#include <stdint.h>
// Four unsigned lanes on both targets (SSE2 on x86-64, NEON on ARM64).
typedef uint32_t u32x4 __attribute__((vector_size(16)));
#ifdef _WIN32
#include <windows.h>
#else
#include <stdio.h>
#endif
enum { N = 16384 };
static uint32_t keys[N], index_of[N], last[4096];
static uint8_t bytes[4*N];
static uint32_t mix(uint32_t x) { return (x ^ (x >> 13)) * 0x85ebca6bu; }
static uint32_t rotate(uint32_t x) { return ((x << 9) | (x >> 23)) + 0x9e3779b9u; }
static uint32_t (*volatile steps[])(uint32_t) = { mix, rotate };

static void sift(unsigned root, unsigned size) {
    unsigned item = index_of[root];
    for (unsigned child = root*2+1; child < size; child = child*2+1) {
        if (child+1 < size && keys[index_of[child]] < keys[index_of[child+1]]) child++;
        if (keys[item] >= keys[index_of[child]]) break;
        index_of[root] = index_of[child];
        root = child;
    }
    index_of[root] = item;
}

static uint32_t benchmark(void) {
    uint32_t h = 12345, lanes[4];
    u32x4 sum = {7, 5, 3, 1};
    for (unsigned pass = 0; pass < 24; ++pass) {
        for (unsigned i = 0; i < N; ++i) {
            keys[i] = h = steps[h & 1](h+i);
            index_of[i] = i;
        }
        for (unsigned i = N/2; i--;) sift(i,N);
        for (unsigned i = N-1; i; --i) {
            unsigned top = index_of[0];
            index_of[0] = index_of[i];
            index_of[i] = top;
            sift(0,i);
        }
        for (unsigned i = 0; i < N; i++) {
            unsigned lo = 0, hi = N;
            while (lo < hi) {
                unsigned m = (lo+hi)/2;
                if (keys[index_of[m]] < h) lo = m+1;
                else hi = m;
            }
            h = mix(h + index_of[lo % N]);
            bytes[i] = (uint8_t)h;
        }
#ifdef __clang__
        // Keep input generation scalar. The loop below controls the SIMD mix.
#pragma clang loop vectorize(disable)
#endif
        for (unsigned i = N; i < sizeof bytes; ++i)
            bytes[i] = i%97 ? bytes[i-4096] : (uint8_t)(h+i);
        for (unsigned i = 0; i < sizeof bytes; i+=16) {
            u32x4 x;
            __builtin_memcpy(&x, bytes+i, sizeof x);
            sum += (x >> 5) ^ __builtin_shufflevector(x, x, 1, 2, 3, 0);
        }
        for (unsigned i = 0; i < sizeof bytes;) {
            unsigned slot = ((bytes[i] << 4) ^ bytes[(i+1) % sizeof bytes]) & 4095;
            unsigned src = last[slot], n = 0;
            last[slot] = i;
            if (src < i)
                while (n < 255 && i+n < sizeof bytes && bytes[i+n] == bytes[src+n]) n++;
            uint32_t token = n >= 4 ? ((i-src)<<8) | n : bytes[i];
            h = (h ^ token) * 16777619u;
            i += n >= 4 ? n : 1;
        }
    }
    __builtin_memcpy(lanes, &sum, sizeof lanes);
    return h ^ lanes[0] ^ lanes[1] ^ lanes[2] ^ lanes[3];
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
