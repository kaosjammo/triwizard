// Real-world application and 3D software rendering benchmark suite.
// Compiles identically for Win64 x86-64 and Win64 ARM64 with deterministic CRCs.
#define _WIN32_WINNT 0x0601
#include <windows.h>
#include <stdint.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include <math.h>

#if defined(__x86_64__)
#include <wmmintrin.h>
#include <emmintrin.h>
#endif
#if defined(__aarch64__)
#include <arm_neon.h>
#endif

static inline uint64_t mix64(uint64_t x) {
    x ^= x >> 30; x *= 0xbf58476d1ce4e5b9ULL;
    x ^= x >> 27; x *= 0x94d049bb133111ebULL;
    return x ^ (x >> 31);
}

static inline uint32_t load_u32(const uint8_t *p) {
    uint32_t v;
    memcpy(&v, p, 4);
    return v;
}

static inline void store_u32(uint8_t *p, uint32_t v) {
    memcpy(p, &v, 4);
}

static inline uint16_t load_u16(const uint8_t *p) {
    uint16_t v;
    memcpy(&v, p, 2);
    return v;
}

static inline void store_u16(uint8_t *p, uint16_t v) {
    memcpy(p, &v, 2);
}

// ============================================================================
// 1. Real LZ4 Block Compressor + Decompressor (round-trip verified)
// ============================================================================
static size_t lz4_compress_block(const uint8_t *src, size_t src_len, uint8_t *dst, size_t dst_cap) {
    enum { HASH_LOG = 14, HASH_SIZE = 1 << HASH_LOG, MINMATCH = 4 };
    static uint32_t htab[HASH_SIZE];
    memset(htab, 0, sizeof(htab));

    const uint8_t *ip = src;
    const uint8_t *anchor = src;
    const uint8_t *iend = src + src_len;
    const uint8_t *mflimit = iend - 12;
    const uint8_t *matchlimit = iend - 5;
    uint8_t *op = dst;
    uint8_t *oend = dst + dst_cap;

    if (src_len < 13) goto last_literals;
    ip++;

    while (ip < mflimit) {
        const uint8_t *match;
        uint32_t step = 1;
        uint32_t find_step = 1 << 6;
        for (;;) {
            uint32_t v = load_u32(ip);
            uint32_t h = (v * 2654435761U) >> (32 - HASH_LOG);
            uint32_t ref_off = htab[h];
            htab[h] = (uint32_t)(ip - src);
            match = src + ref_off;
            if (ref_off > 0 && (size_t)(ip - match) < 65535 && load_u32(match) == v) {
                break;
            }
            ip += step;
            step = find_step++ >> 6;
            if (ip >= mflimit) goto last_literals;
        }

        while (ip > anchor && match > src && ip[-1] == match[-1]) {
            ip--;
            match--;
        }

        size_t lit_len = (size_t)(ip - anchor);
        if (op + lit_len + (lit_len / 255) + 8 >= oend) return 0;
        uint8_t *token = op++;
        if (lit_len >= 15) {
            *token = 0xF0;
            size_t rem = lit_len - 15;
            while (rem >= 255) { *op++ = 255; rem -= 255; }
            *op++ = (uint8_t)rem;
        } else {
            *token = (uint8_t)(lit_len << 4);
        }
        memcpy(op, anchor, lit_len);
        op += lit_len;

        store_u16(op, (uint16_t)(ip - match));
        op += 2;

        ip += MINMATCH;
        match += MINMATCH;
        const uint8_t *start = ip;
        while (ip + 4 <= matchlimit && load_u32(ip) == load_u32(match)) {
            ip += 4;
            match += 4;
        }
        while (ip < matchlimit && *ip == *match) {
            ip++;
            match++;
        }
        size_t match_len = (size_t)(ip - start);
        if (match_len >= 15) {
            *token |= 0x0F;
            size_t rem = match_len - 15;
            while (rem >= 255) { *op++ = 255; rem -= 255; }
            *op++ = (uint8_t)rem;
        } else {
            *token |= (uint8_t)match_len;
        }
        anchor = ip;
    }

last_literals:
    {
        size_t last_run = (size_t)(iend - anchor);
        if (op + last_run + (last_run / 255) + 2 >= oend) return 0;
        if (last_run >= 15) {
            *op++ = 0xF0;
            size_t rem = last_run - 15;
            while (rem >= 255) { *op++ = 255; rem -= 255; }
            *op++ = (uint8_t)rem;
        } else {
            *op++ = (uint8_t)(last_run << 4);
        }
        memcpy(op, anchor, last_run);
        op += last_run;
    }
    return (size_t)(op - dst);
}

static size_t lz4_decompress_block(const uint8_t *src, size_t src_len, uint8_t *dst, size_t dst_cap) {
    const uint8_t *ip = src;
    const uint8_t *iend = src + src_len;
    uint8_t *op = dst;
    uint8_t *oend = dst + dst_cap;

    while (ip < iend) {
        uint8_t token = *ip++;
        size_t lit_len = token >> 4;
        if (lit_len == 15) {
            uint8_t s;
            do { s = *ip++; lit_len += s; } while (s == 255);
        }
        if (op + lit_len > oend || ip + lit_len > iend) return 0;
        memcpy(op, ip, lit_len);
        ip += lit_len;
        op += lit_len;
        if (ip >= iend) break;

        uint16_t off = load_u16(ip);
        ip += 2;
        if (off == 0 || (size_t)(op - dst) < off) return 0;
        uint8_t *match = op - off;

        size_t match_len = (token & 0x0F) + 4;
        if ((token & 0x0F) == 15) {
            uint8_t s;
            do { s = *ip++; match_len += s; } while (s == 255);
        }
        if (op + match_len > oend) return 0;
        if (off >= 8) {
            while (match_len >= 8) {
                memcpy(op, match, 8);
                op += 8; match += 8; match_len -= 8;
            }
        }
        while (match_len--) *op++ = *match++;
    }
    return (size_t)(op - dst);
}

__attribute__((noinline))
static uint64_t bench_app_lz4_compress(void) {
    enum { CORPUS_LEN = 1024 * 1024, PASSES = 10 };
    uint8_t *src = (uint8_t *)malloc(CORPUS_LEN);
    uint8_t *comp = (uint8_t *)malloc(CORPUS_LEN + 65536);
    uint8_t *out = (uint8_t *)malloc(CORPUS_LEN);

    // Realistic structured JSON/log + binary record corpus with varying entropy
    static const char *phrases[8] = {
        "{\"id\":1048576,\"region\":\"eu-west-2\",\"status\":\"active\",\"latency_ms\":12.45,\"tags\":[\"gpu\",\"arm64\",\"translator\"]}\n",
        "{\"id\":2097152,\"region\":\"us-east-1\",\"status\":\"cached\",\"latency_ms\":3.14,\"tags\":[\"simd\",\"jit\",\"tso\"]}\n",
        "function render_frame(mesh, camera, light) { return shade_phong(mesh.tris, camera.view_proj, light); }\n",
        "SELECT region, COUNT(*), AVG(latency_ms) FROM telemetry WHERE status='active' GROUP BY region;\n",
        "INFO [2026-12-29T11:30:00Z] trace compiled guest_rip=0x140001a40 host_bytes=320 chains=14\n",
        "WARN [2026-12-29T11:30:01Z] page dirty invalidation range=0x7ff63fcc0000..0x7ff63fcc1000\n",
        "0123456789ABCDEFabcdef_struct_vertex{float x,y,z,nx,ny,nz,u,v;uint32_t rgba;}\n",
        "compression_dictionary_anchor_block_alpha_beta_gamma_delta_epsilon_zeta_eta_theta\n"
    };
    uint64_t rng = 0x9e3779b97f4a7c15ULL;
    size_t pos = 0;
    while (pos < CORPUS_LEN) {
        rng = mix64(rng + pos);
        const char *p = phrases[rng & 7];
        size_t len = strlen(p);
        if (pos + len > CORPUS_LEN) len = CORPUS_LEN - pos;
        memcpy(src + pos, p, len);
        // Perturb digits/bytes to create realistic partial matches
        if (len > 16) {
            src[pos + (rng % (len - 8))] = (uint8_t)('0' + ((rng >> 8) % 10));
            src[pos + ((rng >> 16) % (len - 4))] = (uint8_t)('a' + ((rng >> 24) % 26));
        }
        pos += len;
    }

    uint64_t h = 0;
    for (int pass = 0; pass < PASSES; pass++) {
        src[pass * 97] ^= (uint8_t)(pass + 1);
        size_t clen = lz4_compress_block(src, CORPUS_LEN, comp, CORPUS_LEN + 65536);
        size_t dlen = lz4_decompress_block(comp, clen, out, CORPUS_LEN);
        if (dlen != CORPUS_LEN || memcmp(src, out, CORPUS_LEN) != 0) {
            h ^= 0xdeadbeefULL;
        }
        h = mix64(h ^ clen ^ (uint64_t)comp[clen / 2] ^ (uint64_t)out[(pass * 131071) & (CORPUS_LEN - 1)]);
    }
    free(src); free(comp); free(out);
    return h;
}

// ============================================================================
// 2. Real JSON Parser + Order-16 B-Tree Index + SQL Aggregation Engine
// ============================================================================
#define BT_ORDER 16
#define BT_MAX_KEYS (BT_ORDER - 1)
#define BT_MIN_KEYS (BT_ORDER / 2 - 1)

typedef struct {
    int32_t id;
    int32_t category;
    int32_t score;
    int32_t active;
} Row;

typedef struct BtNode {
    int n;
    int leaf;
    int32_t keys[BT_MAX_KEYS];
    Row vals[BT_MAX_KEYS];
    struct BtNode *child[BT_ORDER];
} BtNode;

static BtNode *bt_pool;
static int bt_pool_idx;

static BtNode *bt_alloc(int leaf) {
    BtNode *n = &bt_pool[bt_pool_idx++];
    n->n = 0;
    n->leaf = leaf;
    return n;
}

static void bt_split(BtNode *parent, int idx) {
    BtNode *y = parent->child[idx];
    BtNode *z = bt_alloc(y->leaf);
    int mid = BT_MAX_KEYS / 2;
    z->n = y->n - mid - 1;
    for (int j = 0; j < z->n; j++) {
        z->keys[j] = y->keys[mid + 1 + j];
        z->vals[j] = y->vals[mid + 1 + j];
    }
    if (!y->leaf) {
        for (int j = 0; j <= z->n; j++) z->child[j] = y->child[mid + 1 + j];
    }
    y->n = mid;
    for (int j = parent->n; j >= idx + 1; j--) parent->child[j + 1] = parent->child[j];
    parent->child[idx + 1] = z;
    for (int j = parent->n - 1; j >= idx; j--) {
        parent->keys[j + 1] = parent->keys[j];
        parent->vals[j + 1] = parent->vals[j];
    }
    parent->keys[idx] = y->keys[mid];
    parent->vals[idx] = y->vals[mid];
    parent->n++;
}

static void bt_insert_nonfull(BtNode *x, int32_t k, Row v) {
    int i = x->n - 1;
    if (x->leaf) {
        while (i >= 0 && k < x->keys[i]) {
            x->keys[i + 1] = x->keys[i];
            x->vals[i + 1] = x->vals[i];
            i--;
        }
        x->keys[i + 1] = k;
        x->vals[i + 1] = v;
        x->n++;
    } else {
        while (i >= 0 && k < x->keys[i]) i--;
        i++;
        if (x->child[i]->n == BT_MAX_KEYS) {
            bt_split(x, i);
            if (k > x->keys[i]) i++;
        }
        bt_insert_nonfull(x->child[i], k, v);
    }
}

static BtNode *bt_insert(BtNode *root, int32_t k, Row v) {
    if (root->n == BT_MAX_KEYS) {
        BtNode *s = bt_alloc(0);
        s->child[0] = root;
        bt_split(s, 0);
        int i = (k > s->keys[0]) ? 1 : 0;
        bt_insert_nonfull(s->child[i], k, v);
        return s;
    }
    bt_insert_nonfull(root, k, v);
    return root;
}

static const Row *bt_find(const BtNode *x, int32_t k) {
    while (x) {
        int lo = 0, hi = x->n;
        while (lo < hi) {
            int mid = (lo + hi) >> 1;
            if (x->keys[mid] < k) lo = mid + 1;
            else hi = mid;
        }
        if (lo < x->n && x->keys[lo] == k) return &x->vals[lo];
        if (x->leaf) return NULL;
        x = x->child[lo];
    }
    return NULL;
}

static void bt_range_agg(const BtNode *x, int32_t lo_k, int32_t hi_k, int64_t group_sum[16], int64_t group_cnt[16]) {
    int i = 0;
    while (i < x->n && x->keys[i] < lo_k) i++;
    for (; i < x->n; i++) {
        if (!x->leaf) bt_range_agg(x->child[i], lo_k, hi_k, group_sum, group_cnt);
        if (x->keys[i] > hi_k) return;
        if (x->vals[i].active) {
            int c = x->vals[i].category & 15;
            group_sum[c] += x->vals[i].score;
            group_cnt[c] += 1;
        }
    }
    if (!x->leaf) bt_range_agg(x->child[i], lo_k, hi_k, group_sum, group_cnt);
}

static int parse_int_fast(const char **p) {
    const char *s = *p;
    int neg = 0, v = 0;
    while (*s == ' ' || *s == ':') s++;
    if (*s == '-') { neg = 1; s++; }
    while (*s >= '0' && *s <= '9') { v = v * 10 + (*s - '0'); s++; }
    *p = s;
    return neg ? -v : v;
}

__attribute__((noinline))
static uint64_t bench_app_json_sql_btree(void) {
    enum { NROWS = 28000, MAX_NODES = 12000 };
    // Build a realistic JSON lines buffer (~1.8 MB)
    char *json = (char *)malloc(NROWS * 72);
    char *wp = json;
    uint64_t rng = 0x123456789abcdef0ULL;
    for (int i = 0; i < NROWS; i++) {
        rng = mix64(rng + (uint64_t)i);
        int id = (int)((rng & 0x7fffff) ^ (uint64_t)(i * 31));
        int cat = (int)((rng >> 24) & 15);
        int score = (int)((rng >> 32) % 20000) - 5000;
        int act = (int)((rng >> 48) & 1);
        wp += sprintf(wp, "{\"id\":%d,\"cat\":%d,\"score\":%d,\"act\":%d}\n", id, cat, score, act);
    }
    *wp = '\0';

    bt_pool = (BtNode *)malloc(sizeof(BtNode) * MAX_NODES);
    bt_pool_idx = 0;
    BtNode *root = bt_alloc(1);

    // Parse every JSON object and insert into B-Tree
    const char *p = json;
    int32_t sample_keys[256];
    int n_parsed = 0;
    while (*p) {
        while (*p && *p != '{') p++;
        if (!*p) break;
        Row r = {0, 0, 0, 0};
        while (*p && *p != '}') {
            if (*p == '"') {
                p++;
                if (p[0] == 'i' && p[1] == 'd') { p += 3; r.id = parse_int_fast(&p); }
                else if (p[0] == 'c' && p[1] == 'a') { p += 4; r.category = parse_int_fast(&p); }
                else if (p[0] == 's' && p[1] == 'c') { p += 6; r.score = parse_int_fast(&p); }
                else if (p[0] == 'a' && p[1] == 'c') { p += 4; r.active = parse_int_fast(&p); }
                else { while (*p && *p != '"') p++; if (*p) p++; }
            } else {
                p++;
            }
        }
        if (*p == '}') p++;
        root = bt_insert(root, r.id, r);
        if ((n_parsed & 127) == 0 && (n_parsed >> 7) < 256) {
            sample_keys[n_parsed >> 7] = r.id;
        }
        n_parsed++;
    }

    // Run point lookups + 120 SQL range-aggregation queries
    uint64_t h = (uint64_t)n_parsed;
    for (int rep = 0; rep < 80; rep++) {
        for (int i = 0; i < 200; i++) {
            const Row *found = bt_find(root, sample_keys[i]);
            if (found) h = mix64(h ^ (uint64_t)(uint32_t)found->score ^ (uint64_t)found->category);
        }
    }
    int64_t gsum[16], gcnt[16];
    for (int q = 0; q < 120; q++) {
        memset(gsum, 0, sizeof(gsum));
        memset(gcnt, 0, sizeof(gcnt));
        int32_t lo = (q * 60000) & 0x3fffff;
        int32_t hi = lo + 250000;
        bt_range_agg(root, lo, hi, gsum, gcnt);
        for (int c = 0; c < 16; c++) {
            h = mix64(h ^ (uint64_t)gsum[c] ^ ((uint64_t)gcnt[c] << 20));
        }
    }
    free(bt_pool);
    free(json);
    return h;
}

// ============================================================================
// 3. Real ChaCha20 Stream Cipher (RFC 8439, 4 MiB x 4 passes)
// ============================================================================
static inline uint32_t rotl32(uint32_t v, int c) { return (v << c) | (v >> (32 - c)); }

#define QR(a, b, c, d) \
    a += b; d ^= a; d = rotl32(d, 16); \
    c += d; b ^= c; b = rotl32(b, 12); \
    a += b; d ^= a; d = rotl32(d, 8);  \
    c += d; b ^= c; b = rotl32(b, 7);

static void chacha20_xor(uint8_t *buf, size_t len, const uint32_t key[8], const uint32_t nonce[3], uint32_t counter) {
    uint32_t st[16], x[16];
    st[0] = 0x61707865; st[1] = 0x3320646e; st[2] = 0x79622d32; st[3] = 0x6b206574;
    for (int i = 0; i < 8; i++) st[4 + i] = key[i];
    st[12] = counter; st[13] = nonce[0]; st[14] = nonce[1]; st[15] = nonce[2];

    for (size_t off = 0; off < len; off += 64) {
        memcpy(x, st, 64);
        for (int r = 0; r < 10; r++) {
            QR(x[0], x[4], x[8],  x[12]);
            QR(x[1], x[5], x[9],  x[13]);
            QR(x[2], x[6], x[10], x[14]);
            QR(x[3], x[7], x[11], x[15]);
            QR(x[0], x[5], x[10], x[15]);
            QR(x[1], x[6], x[11], x[12]);
            QR(x[2], x[7], x[8],  x[13]);
            QR(x[3], x[4], x[9],  x[14]);
        }
        for (int i = 0; i < 16; i++) {
            uint32_t ks = x[i] + st[i];
            store_u32(buf + off + i * 4, load_u32(buf + off + i * 4) ^ ks);
        }
        st[12]++;
    }
}

__attribute__((noinline))
static uint64_t bench_app_chacha20(void) {
    enum { LEN = 2 * 1024 * 1024, PASSES = 6 };
    uint8_t *buf = (uint8_t *)malloc(LEN);
    for (size_t i = 0; i < LEN; i++) buf[i] = (uint8_t)((i * 131 + 17) & 0xff);
    uint32_t key[8] = {0x03020100,0x07060504,0x0b0a0908,0x0f0e0d0c,0x13121110,0x17161514,0x1b1a1918,0x1f1e1d1c};
    uint32_t nonce[3] = {0x09000000, 0x4a000000, 0x00000000};
    for (int p = 0; p < PASSES; p++) {
        chacha20_xor(buf, LEN, key, nonce, (uint32_t)(p + 1));
    }
    uint64_t h = 0;
    for (size_t i = 0; i < LEN; i += 64) {
        h = mix64(h ^ load_u32(buf + i) ^ ((uint64_t)load_u32(buf + i + 32) << 32));
    }
    free(buf);
    return h;
}

// ============================================================================
// 4. Real Hardware-Dispatched AES-128-CTR (x86 AES-NI via CPUID vs ARM64 Crypto)
// ============================================================================
static int g_aes_hw_used = 0;

#if defined(__x86_64__)
static int cpu_has_aesni(void) {
    uint32_t eax = 1, ebx = 0, ecx = 0, edx = 0;
    __asm__ __volatile__("cpuid" : "+a"(eax), "=b"(ebx), "=c"(ecx), "=d"(edx));
    return (ecx >> 25) & 1;
}

__attribute__((target("aes")))
static __m128i aes128_assist(__m128i temp1, __m128i temp2) {
    temp2 = _mm_shuffle_epi32(temp2, 0xff);
    __m128i temp3 = _mm_slli_si128(temp1, 0x4);
    temp1 = _mm_xor_si128(temp1, temp3);
    temp3 = _mm_slli_si128(temp3, 0x4);
    temp1 = _mm_xor_si128(temp1, temp3);
    temp3 = _mm_slli_si128(temp3, 0x4);
    temp1 = _mm_xor_si128(temp1, temp3);
    return _mm_xor_si128(temp1, temp2);
}

__attribute__((target("aes"), noinline))
static void aes128_ctr_hw(uint8_t *buf, size_t len, const uint8_t key[16]) {
    __m128i rk[11];
    rk[0] = _mm_loadu_si128((const __m128i *)key);
    rk[1] = aes128_assist(rk[0], _mm_aeskeygenassist_si128(rk[0], 0x01));
    rk[2] = aes128_assist(rk[1], _mm_aeskeygenassist_si128(rk[1], 0x02));
    rk[3] = aes128_assist(rk[2], _mm_aeskeygenassist_si128(rk[2], 0x04));
    rk[4] = aes128_assist(rk[3], _mm_aeskeygenassist_si128(rk[3], 0x08));
    rk[5] = aes128_assist(rk[4], _mm_aeskeygenassist_si128(rk[4], 0x10));
    rk[6] = aes128_assist(rk[5], _mm_aeskeygenassist_si128(rk[5], 0x20));
    rk[7] = aes128_assist(rk[6], _mm_aeskeygenassist_si128(rk[6], 0x40));
    rk[8] = aes128_assist(rk[7], _mm_aeskeygenassist_si128(rk[7], 0x80));
    rk[9] = aes128_assist(rk[8], _mm_aeskeygenassist_si128(rk[8], 0x1b));
    rk[10] = aes128_assist(rk[9], _mm_aeskeygenassist_si128(rk[9], 0x36));

    uint64_t ctr = 1;
    for (size_t off = 0; off < len; off += 16) {
        __m128i blk = _mm_set_epi64x((long long)(ctr++), 0x0102030405060708LL);
        blk = _mm_xor_si128(blk, rk[0]);
        for (int r = 1; r <= 9; r++) blk = _mm_aesenc_si128(blk, rk[r]);
        blk = _mm_aesenclast_si128(blk, rk[10]);
        __m128i data = _mm_loadu_si128((const __m128i *)(buf + off));
        _mm_storeu_si128((__m128i *)(buf + off), _mm_xor_si128(data, blk));
    }
}
#elif defined(__aarch64__)
static const uint8_t AES_SBOX[256] = {
    0x63,0x7c,0x77,0x7b,0xf2,0x6b,0x6f,0xc5,0x30,0x01,0x67,0x2b,0xfe,0xd7,0xab,0x76,
    0xca,0x82,0xc9,0x7d,0xfa,0x59,0x47,0xf0,0xad,0xd4,0xa2,0xaf,0x9c,0xa4,0x72,0xc0,
    0xb7,0xfd,0x93,0x26,0x36,0x3f,0xf7,0xcc,0x34,0xa5,0xe5,0xf1,0x71,0xd8,0x31,0x15,
    0x04,0xc7,0x23,0xc3,0x18,0x96,0x05,0x9a,0x07,0x12,0x80,0xe2,0xeb,0x27,0xb2,0x75,
    0x09,0x83,0x2c,0x1a,0x1b,0x6e,0x5a,0xa0,0x52,0x3b,0xd6,0xb3,0x29,0xe3,0x2f,0x84,
    0x53,0xd1,0x00,0xed,0x20,0xfc,0xb1,0x5b,0x6a,0xcb,0xbe,0x39,0x4a,0x4c,0x58,0xcf,
    0xd0,0xef,0xaa,0xfb,0x43,0x4d,0x33,0x85,0x45,0xf9,0x02,0x7f,0x50,0x3c,0x9f,0xa8,
    0x51,0xa3,0x40,0x8f,0x92,0x9d,0x38,0xf5,0xbc,0xb6,0xda,0x21,0x10,0xff,0xf3,0xd2,
    0xcd,0x0c,0x13,0xec,0x5f,0x97,0x44,0x17,0xc4,0xa7,0x7e,0x3d,0x64,0x5d,0x19,0x73,
    0x60,0x81,0x4f,0xdc,0x22,0x2a,0x90,0x88,0x46,0xee,0xb8,0x14,0xde,0x5e,0x0b,0xdb,
    0xe0,0x32,0x3a,0x0a,0x49,0x06,0x24,0x5c,0xc2,0xd3,0xac,0x62,0x91,0x95,0xe4,0x79,
    0xe7,0xc8,0x37,0x6d,0x8d,0xd5,0x4e,0xa9,0x6c,0x56,0xf4,0xea,0x65,0x7a,0xae,0x08,
    0xba,0x78,0x25,0x2e,0x1c,0xa6,0xb4,0xc6,0xe8,0xdd,0x74,0x1f,0x4b,0xbd,0x8b,0x8a,
    0x70,0x3e,0xb5,0x66,0x48,0x03,0xf6,0x0e,0x61,0x35,0x57,0xb9,0x86,0xc1,0x1d,0x9e,
    0xe1,0xf8,0x98,0x11,0x69,0xd9,0x8e,0x94,0x9b,0x1e,0x87,0xe9,0xce,0x55,0x28,0xdf,
    0x8c,0xa1,0x89,0x0d,0xbf,0xe6,0x42,0x68,0x41,0x99,0x2d,0x0f,0xb0,0x54,0xbb,0x16
};

__attribute__((target("crypto"), noinline))
static void aes128_ctr_hw(uint8_t *buf, size_t len, const uint8_t key[16]) {
    static const uint8_t rcon[10] = {0x01,0x02,0x04,0x08,0x10,0x20,0x40,0x80,0x1b,0x36};
    uint8_t rk_raw[11][16];
    memcpy(rk_raw[0], key, 16);
    for (int r = 1; r <= 10; r++) {
        uint8_t t[4] = {
            AES_SBOX[rk_raw[r-1][13]] ^ rcon[r-1],
            AES_SBOX[rk_raw[r-1][14]],
            AES_SBOX[rk_raw[r-1][15]],
            AES_SBOX[rk_raw[r-1][12]]
        };
        for (int i = 0; i < 4; i++) rk_raw[r][i] = rk_raw[r-1][i] ^ t[i];
        for (int i = 4; i < 16; i++) rk_raw[r][i] = rk_raw[r-1][i] ^ rk_raw[r][i-4];
    }
    uint8x16_t rk[11];
    for (int r = 0; r <= 10; r++) rk[r] = vld1q_u8(rk_raw[r]);

    uint64_t ctr = 1;
    for (size_t off = 0; off < len; off += 16) {
        uint64_t blk64[2] = { 0x0102030405060708ULL, ctr++ };
        uint8x16_t blk = vreinterpretq_u8_u64(vld1q_u64(blk64));
        for (int r = 0; r < 9; r++) {
            blk = vaesmcq_u8(vaeseq_u8(blk, rk[r]));
        }
        blk = veorq_u8(vaeseq_u8(blk, rk[9]), rk[10]);
        uint8x16_t data = vld1q_u8(buf + off);
        vst1q_u8(buf + off, veorq_u8(data, blk));
    }
}
#endif

__attribute__((noinline))
static uint64_t bench_app_aes128_hw(void) {
    enum { LEN = 8 * 1024 * 1024, PASSES = 6 };
    uint8_t *buf = (uint8_t *)malloc(LEN);
    for (size_t i = 0; i < LEN; i += 4) store_u32(buf + i, (uint32_t)(i * 2654435761U));
    const uint8_t key[16] = {
        0x2b,0x7e,0x15,0x16,0x28,0xae,0xd2,0xa6,0xab,0xf7,0x15,0x88,0x09,0xcf,0x4f,0x3c
    };
#if defined(__x86_64__)
    g_aes_hw_used = cpu_has_aesni();
    if (!g_aes_hw_used) { free(buf); return 0xdead0001ULL; }
#else
    g_aes_hw_used = 1;
#endif
    for (int p = 0; p < PASSES; p++) {
        aes128_ctr_hw(buf, LEN, key);
    }
    uint64_t h = 0;
    for (size_t i = 0; i < LEN; i += 64) {
        h = mix64(h ^ load_u32(buf + i) ^ ((uint64_t)load_u32(buf + i + 16) << 32));
    }
    free(buf);
    return h;
}

// ============================================================================
// 5. Real 3D Software Renderer (Transform + Clip + Z-Buffer + Textured Blinn-Phong)
// ============================================================================
typedef struct { float x, y, z; } Vec3;
typedef struct { float x, y, z, w; } Vec4;
typedef struct { Vec3 p, n; float u, v; } Vertex;
typedef struct { uint16_t a, b, c; uint8_t mat; } Tri;

static inline Vec3 v3_sub(Vec3 a, Vec3 b) { return (Vec3){a.x-b.x, a.y-b.y, a.z-b.z}; }
static inline Vec3 v3_cross(Vec3 a, Vec3 b) {
    return (Vec3){a.y*b.z - a.z*b.y, a.z*b.x - a.x*b.z, a.x*b.y - a.y*b.x};
}
static inline float v3_dot(Vec3 a, Vec3 b) { return a.x*b.x + a.y*b.y + a.z*b.z; }
static inline Vec3 v3_norm(Vec3 v) {
    float l = sqrtf(v3_dot(v, v) + 1e-12f);
    return (Vec3){v.x / l, v.y / l, v.z / l};
}

static inline float edge_fn(float ax, float ay, float bx, float by, float cx, float cy) {
    return (cx - ax) * (by - ay) - (cy - ay) * (bx - ax);
}

static inline int clamp255(float x) {
    int v = (int)(x * 255.0f);
    if (v < 0) return 0;
    if (v > 255) return 255;
    return v;
}

__attribute__((noinline))
static uint64_t bench_app_3d_rasterizer(const char *dump_ppm) {
    enum { W = 384, H = 384, FRAMES = 12 };
    // Build procedural 3D scene: terrain (32x32 grid = 2048 tris) + torus (32x24 = 1536 tris) + sphere (24x16 = 768 tris)
    enum { MAX_V = 4096, MAX_T = 6000 };
    Vertex *verts = (Vertex *)malloc(sizeof(Vertex) * MAX_V);
    Tri *tris = (Tri *)malloc(sizeof(Tri) * MAX_T);
    int nv = 0, nt = 0;

    // 1. Undulating terrain
    int gN = 32;
    int base = nv;
    for (int j = 0; j <= gN; j++) {
        for (int i = 0; i <= gN; i++) {
            float fx = ((float)i / gN) * 6.0f - 3.0f;
            float fz = ((float)j / gN) * 6.0f - 3.0f;
            float fy = -1.1f + 0.25f * sinf(fx * 1.7f) * cosf(fz * 1.5f);
            Vec3 n = v3_norm((Vec3){-0.425f * cosf(fx*1.7f) * cosf(fz*1.5f), 1.0f, 0.375f * sinf(fx*1.7f) * sinf(fz*1.5f)});
            verts[nv++] = (Vertex){{fx, fy, fz}, n, (float)i * 0.5f, (float)j * 0.5f};
        }
    }
    for (int j = 0; j < gN; j++) {
        for (int i = 0; i < gN; i++) {
            uint16_t v0 = (uint16_t)(base + j * (gN + 1) + i);
            uint16_t v1 = v0 + 1;
            uint16_t v2 = v0 + (gN + 1);
            uint16_t v3 = v2 + 1;
            tris[nt++] = (Tri){v0, v2, v1, 0};
            tris[nt++] = (Tri){v1, v2, v3, 0};
        }
    }

    // 2. Torus
    int tU = 32, tV = 20;
    base = nv;
    for (int i = 0; i <= tU; i++) {
        float u = (float)i / tU * 6.2831853f;
        float cu = cosf(u), su = sinf(u);
        for (int j = 0; j <= tV; j++) {
            float v = (float)j / tV * 6.2831853f;
            float cv = cosf(v), sv = sinf(v);
            float R = 1.05f, r = 0.36f;
            Vec3 p = {(R + r * cv) * cu, 0.25f + r * sv, (R + r * cv) * su};
            Vec3 n = {cv * cu, sv, cv * su};
            verts[nv++] = (Vertex){p, n, (float)i * 0.25f, (float)j * 0.25f};
        }
    }
    for (int i = 0; i < tU; i++) {
        for (int j = 0; j < tV; j++) {
            uint16_t v0 = (uint16_t)(base + i * (tV + 1) + j);
            uint16_t v1 = v0 + 1;
            uint16_t v2 = v0 + (tV + 1);
            uint16_t v3 = v2 + 1;
            tris[nt++] = (Tri){v0, v1, v2, 1};
            tris[nt++] = (Tri){v1, v3, v2, 1};
        }
    }

    // 3. Central sphere
    int sU = 24, sV = 14;
    base = nv;
    for (int j = 0; j <= sV; j++) {
        float phi = (float)j / sV * 3.14159265f;
        float sp = sinf(phi), cp = cosf(phi);
        for (int i = 0; i <= sU; i++) {
            float th = (float)i / sU * 6.2831853f;
            Vec3 n = {sp * cosf(th), cp, sp * sinf(th)};
            Vec3 p = {n.x * 0.55f, 0.35f + n.y * 0.55f, n.z * 0.55f};
            verts[nv++] = (Vertex){p, n, (float)i * 0.25f, (float)j * 0.25f};
        }
    }
    for (int j = 0; j < sV; j++) {
        for (int i = 0; i < sU; i++) {
            uint16_t v0 = (uint16_t)(base + j * (sU + 1) + i);
            uint16_t v1 = v0 + 1;
            uint16_t v2 = v0 + (sU + 1);
            uint16_t v3 = v2 + 1;
            tris[nt++] = (Tri){v0, v2, v1, 2};
            tris[nt++] = (Tri){v1, v2, v3, 2};
        }
    }

    uint32_t *fb = (uint32_t *)malloc(sizeof(uint32_t) * W * H);
    float *zb = (float *)malloc(sizeof(float) * W * H);
    Vec4 *proj = (Vec4 *)malloc(sizeof(Vec4) * nv);
    Vec3 *wnorm = (Vec3 *)malloc(sizeof(Vec3) * nv);
    Vec3 *wpos = (Vec3 *)malloc(sizeof(Vec3) * nv);

    uint64_t crc = 0;
    for (int f = 0; f < FRAMES; f++) {
        float ang = 0.35f + (float)f * 0.22f;
        float ca = cosf(ang), sa = sinf(ang);
        float pitch = 0.38f;
        float cp = cosf(pitch), sp = sinf(pitch);
        Vec3 light1 = v3_norm((Vec3){cosf(ang * 1.3f), 0.9f, sinf(ang * 1.3f)});
        Vec3 light2 = v3_norm((Vec3){-0.6f, 0.5f, -0.7f});
        Vec3 cam_pos = {0.0f, 1.35f, 3.6f};

        for (int i = 0; i < W * H; i++) {
            fb[i] = 0xff141c2cU;
            zb[i] = 1e9f;
        }

        // Vertex transform + perspective projection
        float fov_scale = (float)W * 0.78f;
        for (int i = 0; i < nv; i++) {
            Vec3 p = verts[i].p;
            Vec3 n = verts[i].n;
            // Rotate scene around Y
            Vec3 rp = {p.x * ca - p.z * sa, p.y, p.x * sa + p.z * ca};
            Vec3 rn = {n.x * ca - n.z * sa, n.y, n.x * sa + n.z * ca};
            wpos[i] = rp;
            wnorm[i] = rn;
            // Camera view space
            float vx = rp.x - cam_pos.x;
            float vy0 = rp.y - cam_pos.y;
            float vz0 = rp.z - cam_pos.z;
            float vy = vy0 * cp - vz0 * sp;
            float vz = -(vy0 * sp + vz0 * cp); // positive forward
            if (vz < 0.2f) vz = 0.2f;
            float invz = 1.0f / vz;
            proj[i] = (Vec4){
                (float)W * 0.5f + vx * invz * fov_scale,
                (float)H * 0.5f - vy * invz * fov_scale,
                vz,
                invz
            };
        }

        // Triangle rasterization with Z-buffer & Blinn-Phong + procedural texture
        for (int t = 0; t < nt; t++) {
            int ia = tris[t].a, ib = tris[t].b, ic = tris[t].c;
            Vec4 a = proj[ia], b = proj[ib], c = proj[ic];
            if (a.z <= 0.25f || b.z <= 0.25f || c.z <= 0.25f) continue;
            float area = edge_fn(a.x, a.y, b.x, b.y, c.x, c.y);
            if (area <= 1e-3f) continue; // backface cull
            float inv_area = 1.0f / area;

            int minx = (int)floorf(fminf(a.x, fminf(b.x, c.x)));
            int maxx = (int)ceilf(fmaxf(a.x, fmaxf(b.x, c.x)));
            int miny = (int)floorf(fminf(a.y, fminf(b.y, c.y)));
            int maxy = (int)ceilf(fmaxf(a.y, fmaxf(b.y, c.y)));
            if (minx < 0) minx = 0; if (maxx >= W) maxx = W - 1;
            if (miny < 0) miny = 0; if (maxy >= H) maxy = H - 1;
            if (minx > maxx || miny > maxy) continue;

            // Per-vertex Blinn-Phong lighting
            float lr[3], lg[3], lb[3];
            int ids[3] = {ia, ib, ic};
            uint8_t mat = tris[t].mat;
            for (int k = 0; k < 3; k++) {
                Vec3 N = wnorm[ids[k]];
                Vec3 V = v3_norm(v3_sub(cam_pos, wpos[ids[k]]));
                float d1 = fmaxf(0.0f, v3_dot(N, light1));
                float d2 = fmaxf(0.0f, v3_dot(N, light2)) * 0.45f;
                Vec3 H1 = v3_norm((Vec3){light1.x + V.x, light1.y + V.y, light1.z + V.z});
                float sp1 = powf(fmaxf(0.0f, v3_dot(N, H1)), 16.0f) * 0.55f;
                float br = (mat == 0) ? 0.35f : (mat == 1) ? 0.90f : 0.25f;
                float bg = (mat == 0) ? 0.65f : (mat == 1) ? 0.45f : 0.72f;
                float bb = (mat == 0) ? 0.38f : (mat == 1) ? 0.22f : 0.95f;
                float diff = 0.16f + d1 * 0.85f + d2;
                lr[k] = br * diff + sp1;
                lg[k] = bg * diff + sp1 * 0.95f;
                lb[k] = bb * diff + sp1 * 0.90f;
            }
            float ua = verts[ia].u * a.w, ub = verts[ib].u * b.w, uc = verts[ic].u * c.w;
            float va = verts[ia].v * a.w, vb = verts[ib].v * b.w, vc = verts[ic].v * c.w;

            for (int y = miny; y <= maxy; y++) {
                float py = (float)y + 0.5f;
                for (int x = minx; x <= maxx; x++) {
                    float px = (float)x + 0.5f;
                    float w0 = edge_fn(b.x, b.y, c.x, c.y, px, py);
                    if (w0 < 0.0f) continue;
                    float w1 = edge_fn(c.x, c.y, a.x, a.y, px, py);
                    if (w1 < 0.0f) continue;
                    float w2 = edge_fn(a.x, a.y, b.x, b.y, px, py);
                    if (w2 < 0.0f) continue;
                    w0 *= inv_area; w1 *= inv_area; w2 *= inv_area;
                    float invz = w0 * a.w + w1 * b.w + w2 * c.w;
                    float depth = 1.0f / invz;
                    int idx = y * W + x;
                    if (depth < zb[idx]) {
                        zb[idx] = depth;
                        float u = (w0 * ua + w1 * ub + w2 * uc) * depth;
                        float v = (w0 * va + w1 * vb + w2 * vc) * depth;
                        int chk = (((int)floorf(u * 2.0f) ^ (int)floorf(v * 2.0f)) & 1);
                        float tex = chk ? 1.0f : 0.72f;
                        int R = clamp255((w0 * lr[0] + w1 * lr[1] + w2 * lr[2]) * tex);
                        int G = clamp255((w0 * lg[0] + w1 * lg[1] + w2 * lg[2]) * tex);
                        int B = clamp255((w0 * lb[0] + w1 * lb[1] + w2 * lb[2]) * tex);
                        fb[idx] = 0xff000000U | ((uint32_t)R << 16) | ((uint32_t)G << 8) | (uint32_t)B;
                    }
                }
            }
        }
        if (dump_ppm && f == 0) {
            FILE *fp = fopen(dump_ppm, "wb");
            if (fp) {
                fprintf(fp, "P6\n%d %d\n255\n", W, H);
                for (int i = 0; i < W * H; i++) {
                    uint8_t rgb[3] = {(uint8_t)(fb[i] >> 16), (uint8_t)(fb[i] >> 8), (uint8_t)fb[i]};
                    fwrite(rgb, 1, 3, fp);
                }
                fclose(fp);
            }
        }
        // Quantized robust frame checksum (tolerates 0-bit diff on integer pixels; compare x64 HEX vs FEX bit-for-bit!)
        for (int i = 0; i < W * H; i += 17) {
            crc = mix64(crc ^ fb[i]);
        }
    }
    free(verts); free(tris); free(fb); free(zb); free(proj); free(wnorm); free(wpos);
    return crc;
}

typedef uint64_t (*BenchFn)(void);

int main(int argc, char **argv) {
    const char *filter = (argc >= 2 && argv[1][0] != '-') ? argv[1] : NULL;
    const char *dump_ppm = NULL;
    for (int i = 1; i + 1 < argc; i++) {
        if (strcmp(argv[i], "--dump-ppm") == 0) dump_ppm = argv[i + 1];
    }
    LARGE_INTEGER freq, t0, t1;
    QueryPerformanceFrequency(&freq);

    struct { const char *name; BenchFn fn; } suite[] = {
        { "app_lz4_compress",   bench_app_lz4_compress },
        { "app_json_sql_btree", bench_app_json_sql_btree },
        { "app_chacha20",       bench_app_chacha20 },
        { "app_aes128_hw",      bench_app_aes128_hw },
    };
    for (int i = 0; i < (int)(sizeof(suite) / sizeof(suite[0])); i++) {
        if (filter && strcmp(filter, suite[i].name) != 0) continue;
        QueryPerformanceCounter(&t0);
        uint64_t crc = suite[i].fn();
        QueryPerformanceCounter(&t1);
        double ms = (double)(t1.QuadPart - t0.QuadPart) * 1000.0 / (double)freq.QuadPart;
        if (strcmp(suite[i].name, "app_aes128_hw") == 0) {
            printf("BENCH %s ms=%.3f crc=%016llx aes_hw=%d\n", suite[i].name, ms, (unsigned long long)crc, g_aes_hw_used);
        } else {
            printf("BENCH %s ms=%.3f crc=%016llx\n", suite[i].name, ms, (unsigned long long)crc);
        }
        fflush(stdout);
    }
    if (!filter || strcmp(filter, "app_3d_rasterizer") == 0) {
        QueryPerformanceCounter(&t0);
        uint64_t crc = bench_app_3d_rasterizer(dump_ppm);
        QueryPerformanceCounter(&t1);
        double ms = (double)(t1.QuadPart - t0.QuadPart) * 1000.0 / (double)freq.QuadPart;
        printf("BENCH app_3d_rasterizer ms=%.3f crc=%016llx\n", ms, (unsigned long long)crc);
        fflush(stdout);
    }
    return 0;
}
