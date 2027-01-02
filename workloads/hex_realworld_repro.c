#include <stdint.h>
#include <stdio.h>
#include <string.h>

#if !defined(__x86_64__)
#error "hex_realworld_repro.c must be compiled for x86-64"
#endif

// Minimal reproducers for real-world HEX v0.4.0 (c5a34b6) bugs exposed by FFmpeg 9.1 Win64.
// Each case verifies exact x86-64 architectural semantics against closed-form reference bytes.
static int check_bytes(const char *name, const uint8_t got[16], const uint8_t exp[16]) {
    if (memcmp(got, exp, 16) == 0) {
        printf("REPRO %-24s PASS\n", name);
        return 0;
    }
    printf("REPRO %-24s FAIL got=", name);
    for (int i = 0; i < 16; i++) printf("%02x", got[i]);
    printf(" exp=");
    for (int i = 0; i < 16; i++) printf("%02x", exp[i]);
    printf("\n");
    return 1;
}

static int test_vpmaddwd_xmm13(void) {
    static const uint8_t a[16] = {1,0, 2,0, 3,0, 4,0, 5,0, 6,0, 7,0, 8,0};
    static const uint8_t b[16] = {10,0, 20,0, 30,0, 40,0, 50,0, 60,0, 70,0, 80,0};
    // Lane sums: [1*10+2*20=50, 3*30+4*40=250, 5*50+6*60=610, 7*70+8*80=1130]
    static const uint8_t exp[16] = {
        0x32,0x00,0x00,0x00, 0xfa,0x00,0x00,0x00,
        0x62,0x02,0x00,0x00, 0x6a,0x04,0x00,0x00
    };
    uint8_t out1[16], out2[16];
    __asm__ volatile(
        "vmovdqu (%1), %%xmm13\n"
        "vmovdqu (%2), %%xmm1\n"
        "vpmaddwd %%xmm1, %%xmm13, %%xmm0\n"
        "vmovdqu %%xmm0, (%0)\n"
        : : "r"(out1), "r"(a), "r"(b) : "xmm0", "xmm1", "xmm13", "memory");
    __asm__ volatile(
        "vmovdqu (%1), %%xmm1\n"
        "vmovdqu (%2), %%xmm13\n"
        "vpmaddwd %%xmm13, %%xmm1, %%xmm0\n"
        "vmovdqu %%xmm0, (%0)\n"
        : : "r"(out2), "r"(a), "r"(b) : "xmm0", "xmm1", "xmm13", "memory");
    return check_bytes("vpmaddwd_s1_xmm13", out1, exp)
         + check_bytes("vpmaddwd_s2_xmm13", out2, exp);
}

static int test_vpack_xmm13(void) {
    static const uint8_t a[16] = {1,0, 2,0, 3,0, 4,0, 5,0, 6,0, 7,0, 8,0};
    static const uint8_t b[16] = {10,0, 20,0, 30,0, 40,0, 50,0, 60,0, 70,0, 80,0};
    static const uint8_t exp_wb[16] = {1,2,3,4,5,6,7,8, 10,20,30,40,50,60,70,80};
    static const uint8_t exp_dw[16] = {
        0xff,0x7f,0xff,0x7f, 0xff,0x7f,0xff,0x7f,
        0xff,0x7f,0xff,0x7f, 0xff,0x7f,0xff,0x7f
    };
    uint8_t out_uswb[16], out_sswb[16], out_ssdw[16];
    __asm__ volatile(
        "vmovdqu (%1), %%xmm1\n"
        "vmovdqu (%2), %%xmm13\n"
        "vpackuswb %%xmm13, %%xmm1, %%xmm0\n"
        "vmovdqu %%xmm0, (%0)\n"
        : : "r"(out_uswb), "r"(a), "r"(b) : "xmm0", "xmm1", "xmm13", "memory");
    __asm__ volatile(
        "vmovdqu (%1), %%xmm1\n"
        "vmovdqu (%2), %%xmm13\n"
        "vpacksswb %%xmm13, %%xmm1, %%xmm0\n"
        "vmovdqu %%xmm0, (%0)\n"
        : : "r"(out_sswb), "r"(a), "r"(b) : "xmm0", "xmm1", "xmm13", "memory");
    __asm__ volatile(
        "vmovdqu (%1), %%xmm1\n"
        "vmovdqu (%2), %%xmm13\n"
        "vpackssdw %%xmm13, %%xmm1, %%xmm0\n"
        "vmovdqu %%xmm0, (%0)\n"
        : : "r"(out_ssdw), "r"(a), "r"(b) : "xmm0", "xmm1", "xmm13", "memory");
    return check_bytes("vpackuswb_s2_xmm13", out_uswb, exp_wb)
         + check_bytes("vpacksswb_s2_xmm13", out_sswb, exp_wb)
         + check_bytes("vpackssdw_s2_xmm13", out_ssdw, exp_dw);
}

static int test_pmaddubsw_legacy(void) {
    static const uint8_t a[16] = {10,20, 30,40, 50,60, 70,80, 90,100, 110,120, 200,255, 255,255};
    static const int8_t  b[16] = {1,2, -1,2, 3,-1, 2,1, 1,1, -2,1, 127,127, -128,-128};
    // Saturated i16 pairwise sums: [50, 50, 90, 220, 190, -100, 32767, -32768]
    static const uint8_t exp[16] = {
        0x32,0x00, 0x32,0x00, 0x5a,0x00, 0xdc,0x00,
        0xbe,0x00, 0x9c,0xff, 0xff,0x7f, 0x00,0x80
    };
    uint8_t out[16];
    __asm__ volatile(
        "movdqu (%1), %%xmm0\n"
        "movdqu (%2), %%xmm1\n"
        "pmaddubsw %%xmm1, %%xmm0\n"
        "movdqu %%xmm0, (%0)\n"
        : : "r"(out), "r"(a), "r"(b) : "xmm0", "xmm1", "memory");
    return check_bytes("ssse3_pmaddubsw_xmm", out, exp);
}

static int test_psignw_xmm14(void) {
    static const int16_t a[8] = {10, -20, 30, -40, 50, -60, 70, -80};
    static const int16_t b[8] = {-1, -5, 0, 7, -2, 0, 3, -9};
    static const int16_t exp[8] = {-10, 20, 0, -40, -50, 0, 70, 80};
    uint8_t out[16];
    __asm__ volatile(
        "movdqu (%1), %%xmm14\n"
        "movdqu (%2), %%xmm1\n"
        "psignw %%xmm1, %%xmm14\n"
        "movdqu %%xmm14, (%0)\n"
        : : "r"(out), "r"(a), "r"(b) : "xmm1", "xmm14", "memory");
    return check_bytes("ssse3_psignw_xmm14", out, (const uint8_t *)exp);
}

static int test_mmx_pshufb_pmulhrsw(void) {
    static const uint8_t a[8] = {0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x80};
    static const uint8_t mask[8] = {7, 6, 5, 4, 3, 2, 1, 0x80};
    static const uint8_t exp_shuf[8] = {0x80, 0x70, 0x60, 0x50, 0x40, 0x30, 0x20, 0x00};
    static const int16_t m1[4] = {16384, -16384, 8192, 32767};
    static const int16_t m2[4] = {16384, 16384, 16384, 16384};
    static const int16_t exp_mul[4] = {8192, -8192, 4096, 16384};
    uint8_t out_s[16] = {0}, exp_s[16] = {0};
    uint8_t out_m[16] = {0}, exp_m[16] = {0};
    memcpy(exp_s, exp_shuf, 8);
    memcpy(exp_m, exp_mul, 8);
    __asm__ volatile(
        "movq (%1), %%mm2\n"
        "movq (%2), %%mm3\n"
        "pshufb %%mm3, %%mm2\n"
        "movq %%mm2, (%0)\n"
        "emms\n"
        : : "r"(out_s), "r"(a), "r"(mask) : "memory");
    __asm__ volatile(
        "movq (%1), %%mm3\n"
        "movq (%2), %%mm6\n"
        "pmulhrsw %%mm6, %%mm3\n"
        "movq %%mm3, (%0)\n"
        "emms\n"
        : : "r"(out_m), "r"(m1), "r"(m2) : "memory");
    return check_bytes("mmx_pshufb", out_s, exp_s)
         + check_bytes("mmx_pmulhrsw", out_m, exp_m);
}

int main(int argc, char **argv) {
    const char *mode = argc > 1 ? argv[1] : "vex-alias";
    int fails = 0;
    if (strcmp(mode, "vex-alias") == 0) {
        fails += test_vpmaddwd_xmm13();
        fails += test_vpack_xmm13();
    } else if (strcmp(mode, "pmaddubsw") == 0) {
        fails += test_pmaddubsw_legacy();
    } else if (strcmp(mode, "psignw-xmm14") == 0) {
        fails += test_psignw_xmm14();
    } else if (strcmp(mode, "mmx-ssse3") == 0) {
        fails += test_mmx_pshufb_pmulhrsw();
    } else if (strcmp(mode, "all") == 0) {
        fails += test_vpmaddwd_xmm13();
        fails += test_vpack_xmm13();
        fails += test_pmaddubsw_legacy();
        fails += test_psignw_xmm14();
        fails += test_mmx_pshufb_pmulhrsw();
    } else {
        fprintf(stderr, "usage: %s [vex-alias|pmaddubsw|psignw-xmm14|mmx-ssse3|all]\n", argv[0]);
        return 2;
    }
    fflush(stdout);
    return fails ? 1 : 0;
}
