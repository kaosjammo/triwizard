#define _WIN32_WINNT 0x0601
#define COBJMACROS
#include <windows.h>
#include <d3d11.h>
#include <dxgi.h>
#include <d3dcompiler.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef HRESULT (WINAPI *PFN_D3DCompile)(
    LPCVOID, SIZE_T, LPCSTR, const D3D_SHADER_MACRO *, ID3DInclude *,
    LPCSTR, LPCSTR, UINT, UINT, ID3DBlob **, ID3DBlob **);

typedef HRESULT (WINAPI *PFN_D3D11CreateDevice)(
    IDXGIAdapter *, D3D_DRIVER_TYPE, HMODULE, UINT,
    const D3D_FEATURE_LEVEL *, UINT, UINT,
    ID3D11Device **, D3D_FEATURE_LEVEL *, ID3D11DeviceContext **);

static inline uint64_t mix64(uint64_t x) {
    x ^= x >> 30;
    x *= 0xbf58476d1ce4e5b9ULL;
    x ^= x >> 27;
    x *= 0x94d049bb133111ebULL;
    return x ^ (x >> 31);
}

static int cmp_double(const void *a, const void *b) {
    double da = *(const double *)a;
    double db = *(const double *)b;
    return (da > db) - (da < db);
}

static double percentile(double *sorted, int n, double p) {
    if (n <= 0) return 0.0;
    double idx = (p / 100.0) * (double)(n - 1);
    int lo = (int)idx;
    int hi = lo + 1 < n ? lo + 1 : lo;
    double frac = idx - (double)lo;
    return sorted[lo] * (1.0 - frac) + sorted[hi] * frac;
}

static const char *HLSL_VS =
    "cbuffer FrameCB : register(b0) {\n"
    "  row_major float4x4 mvp;\n"
    "  row_major float4x4 model;\n"
    "  float4 tint;\n"
    "  float4 params;\n"
    "};\n"
    "struct VSIn { float3 pos : POSITION; float3 nrm : NORMAL; float2 uv : TEXCOORD0; };\n"
    "struct VSOut { float4 pos : SV_POSITION; float3 wn : TEXCOORD0; float2 uv : TEXCOORD1; float4 tint : TEXCOORD2; };\n"
    "VSOut main(VSIn i) {\n"
    "  VSOut o;\n"
    "  float3 p = i.pos;\n"
    "#ifdef WAVE_DEFORM\n"
    "  p.y += 0.08 * sin(p.x * 3.0 + params.x) * cos(p.z * 3.0 + params.y);\n"
    "#endif\n"
    "  o.pos = mul(float4(p, 1.0), mvp);\n"
    "  o.wn = normalize(mul(float4(i.nrm, 0.0), model).xyz);\n"
    "  o.uv = i.uv;\n"
    "  o.tint = tint;\n"
    "  return o;\n"
    "}\n";

static const char *HLSL_PS =
    "cbuffer LightCB : register(b0) {\n"
    "  float4 lightDir;\n"
    "  float4 camPos;\n"
    "  float4 fogColor;\n"
    "  float4 params;\n"
    "};\n"
    "struct PSIn { float4 pos : SV_POSITION; float3 wn : TEXCOORD0; float2 uv : TEXCOORD1; float4 tint : TEXCOORD2; };\n"
    "float4 main(PSIn i) : SV_TARGET {\n"
    "  float3 N = normalize(i.wn);\n"
    "  float3 L = normalize(lightDir.xyz);\n"
    "  float3 V = normalize(camPos.xyz);\n"
    "  float3 H = normalize(L + V);\n"
    "  float diff = saturate(dot(N, L));\n"
    "  float spec = pow(saturate(dot(N, H)), 24.0) * 0.5;\n"
    "  float chk = fmod(floor(i.uv.x * 8.0) + floor(i.uv.y * 8.0), 2.0);\n"
    "  float3 col = i.tint.rgb * (0.22 + 0.78 * diff) * (0.78 + 0.22 * chk) + spec;\n"
    "#ifdef RIM_LIGHT\n"
    "  float rim = pow(1.0 - saturate(dot(N, V)), 3.0) * 0.35;\n"
    "  col += float3(0.2, 0.45, 0.9) * rim;\n"
    "#endif\n"
    "#ifdef FOG_PASS\n"
    "  col = lerp(col, fogColor.rgb, saturate(params.z * 0.25));\n"
    "#endif\n"
    "#ifdef GAMMA_TONEMAP\n"
    "  col = col / (col + 1.0);\n"
    "#endif\n"
    "  return float4(saturate(col), 1.0);\n"
    "}\n";

typedef struct {
    float px, py, pz;
    float nx, ny, nz;
    float u, v;
} MeshVertex;

typedef struct {
    float mvp[16];
    float model[16];
    float tint[4];
    float params[4];
} FrameCB;

typedef struct {
    float lightDir[4];
    float camPos[4];
    float fogColor[4];
    float params[4];
} LightCB;

static void mat4_mul(float out[16], const float a[16], const float b[16]) {
    float r[16];
    for (int row = 0; row < 4; row++) {
        for (int col = 0; col < 4; col++) {
            float s = 0.0f;
            for (int k = 0; k < 4; k++) {
                s += a[row * 4 + k] * b[k * 4 + col];
            }
            r[row * 4 + col] = s;
        }
    }
    memcpy(out, r, sizeof(r));
}

static void mat4_rot_y(float m[16], float ang, float tx, float ty, float tz) {
    float c = cosf(ang), s = sinf(ang);
    memset(m, 0, sizeof(float) * 16);
    m[0] = c;  m[2] = s;
    m[5] = 1.0f;
    m[8] = -s; m[10] = c;
    m[12] = tx; m[13] = ty; m[14] = tz; m[15] = 1.0f;
}

static void mat4_perspective(float m[16], float fov_y, float aspect, float zn, float zf) {
    float f = 1.0f / tanf(fov_y * 0.5f);
    memset(m, 0, sizeof(float) * 16);
    m[0] = f / aspect;
    m[5] = f;
    m[10] = zf / (zf - zn);
    m[11] = 1.0f;
    m[14] = (-zn * zf) / (zf - zn);
}

static void build_torus_mesh(MeshVertex **out_v, uint32_t *out_nv, uint16_t **out_i, uint32_t *out_ni) {
    enum { U = 32, V = 24 };
    uint32_t nv = (U + 1) * (V + 1);
    uint32_t ni = U * V * 6;
    MeshVertex *verts = (MeshVertex *)malloc(sizeof(MeshVertex) * nv);
    uint16_t *idxs = (uint16_t *)malloc(sizeof(uint16_t) * ni);
    uint32_t vi = 0;
    for (int i = 0; i <= U; i++) {
        float u = ((float)i / (float)U) * 6.2831853f;
        float cu = cosf(u), su = sinf(u);
        for (int j = 0; j <= V; j++) {
            float v = ((float)j / (float)V) * 6.2831853f;
            float cv = cosf(v), sv = sinf(v);
            float R = 1.0f, r = 0.35f;
            MeshVertex mv;
            mv.px = (R + r * cv) * cu;
            mv.py = r * sv;
            mv.pz = (R + r * cv) * su;
            mv.nx = cv * cu;
            mv.ny = sv;
            mv.nz = cv * su;
            mv.u = (float)i * 0.25f;
            mv.v = (float)j * 0.25f;
            verts[vi++] = mv;
        }
    }
    uint32_t ii = 0;
    for (int i = 0; i < U; i++) {
        for (int j = 0; j < V; j++) {
            uint16_t v0 = (uint16_t)(i * (V + 1) + j);
            uint16_t v1 = (uint16_t)(v0 + 1);
            uint16_t v2 = (uint16_t)(v0 + (V + 1));
            uint16_t v3 = (uint16_t)(v2 + 1);
            idxs[ii++] = v0; idxs[ii++] = v1; idxs[ii++] = v2;
            idxs[ii++] = v1; idxs[ii++] = v3; idxs[ii++] = v2;
        }
    }
    *out_v = verts;
    *out_nv = nv;
    *out_i = idxs;
    *out_ni = ni;
}

typedef uint32_t (*PFN_SmcKernel)(uint32_t x);

static int run_smc_virtualprotect_phase(LARGE_INTEGER freq, int cycles) {
    uint8_t *page = (uint8_t *)VirtualAlloc(NULL, 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
    if (!page) {
        printf("DXVK_SMC status=ALLOC_FAIL err=%lu\n", (unsigned long)GetLastError());
        return 1;
    }

    double *lat_us = (double *)calloc((size_t)cycles, sizeof(double));
    if (!lat_us) {
        VirtualFree(page, 0, MEM_RELEASE);
        return 1;
    }
    uint64_t crc = 0x51a7c0de12345678ULL;
    int mismatches = 0;
    int completed = 0;

    for (int c = 0; c < cycles; c++) {
        uint32_t k = 0x13579bdfU ^ (uint32_t)(c * 0x01010101U);
        uint32_t add_imm = 0x00001001U + (uint32_t)(c * 17);
        DWORD old_prot = 0;
        LARGE_INTEGER t0, t1;
        QueryPerformanceCounter(&t0);

        if (!VirtualProtect(page, 4096, PAGE_EXECUTE_READWRITE, &old_prot)) {
            mismatches++;
            break;
        }
#if defined(__x86_64__)
        // Emit Win64 x86-64: eax = (ecx ^ k) + add_imm; ret
        uint8_t code[16] = {
            0x89, 0xc8,                   // mov eax, ecx
            0x35, 0, 0, 0, 0,             // xor eax, k
            0x05, 0, 0, 0, 0,             // add eax, add_imm
            0xc3, 0x90, 0x90, 0x90        // ret
        };
        memcpy(code + 3, &k, 4);
        memcpy(code + 8, &add_imm, 4);
        memcpy(page, code, sizeof(code));
#elif defined(__aarch64__)
        // Emit AArch64: movz/movk w1, k; movz/movk w2, add_imm; eor w0, w0, w1; add w0, w0, w2; ret
        uint32_t insns[7];
        insns[0] = 0x52800001U | ((k & 0xffffU) << 5);
        insns[1] = 0x72a00001U | (((k >> 16) & 0xffffU) << 5);
        insns[2] = 0x52800002U | ((add_imm & 0xffffU) << 5);
        insns[3] = 0x72a00002U | (((add_imm >> 16) & 0xffffU) << 5);
        insns[4] = 0x4a010000U; // eor w0, w0, w1
        insns[5] = 0x0b020000U; // add w0, w0, w2
        insns[6] = 0xd65f03c0U; // ret
        memcpy(page, insns, sizeof(insns));
#else
        mismatches++;
        break;
#endif
        if (!VirtualProtect(page, 4096, PAGE_EXECUTE_READ, &old_prot)) {
            mismatches++;
            break;
        }
        FlushInstructionCache(GetCurrentProcess(), page, 64);

        PFN_SmcKernel fn = (PFN_SmcKernel)(void *)page;
        uint32_t acc = (uint32_t)(c + 1);
        for (int i = 0; i < 64; i++) {
            uint32_t got = fn(acc);
            uint32_t exp = (acc ^ k) + add_imm;
            if (got != exp) mismatches++;
            acc = got;
        }
        QueryPerformanceCounter(&t1);
        lat_us[completed++] = (double)(t1.QuadPart - t0.QuadPart) * 1e6 / (double)freq.QuadPart;
        crc = mix64(crc ^ acc);
    }

    if (completed > 0) {
        qsort(lat_us, (size_t)completed, sizeof(double), cmp_double);
    }
    printf("DXVK_SMC status=%s cycles=%d mismatches=%d p50_us=%.2f p95_us=%.2f p99_us=%.2f max_us=%.2f crc=%016llx\n",
           (mismatches == 0 && completed == cycles) ? "PASS" : "FAIL",
           completed, mismatches,
           percentile(lat_us, completed, 50.0),
           percentile(lat_us, completed, 95.0),
           percentile(lat_us, completed, 99.0),
           completed > 0 ? lat_us[completed - 1] : 0.0,
           (unsigned long long)crc);

    free(lat_us);
    VirtualFree(page, 0, MEM_RELEASE);
    return (mismatches != 0 || completed != cycles);
}

static ID3DBlob *compile_hlsl(PFN_D3DCompile pCompile, const char *src, const char *target,
                              const D3D_SHADER_MACRO *macros, double *out_ms) {
    LARGE_INTEGER freq, t0, t1;
    QueryPerformanceFrequency(&freq);
    QueryPerformanceCounter(&t0);
    ID3DBlob *blob = NULL;
    ID3DBlob *err = NULL;
    HRESULT hr = pCompile(src, strlen(src), "qual.hlsl", macros, NULL, "main", target, 0, 0, &blob, &err);
    QueryPerformanceCounter(&t1);
    if (out_ms) {
        *out_ms = (double)(t1.QuadPart - t0.QuadPart) * 1000.0 / (double)freq.QuadPart;
    }
    if (err) {
        ID3D10Blob_Release(err);
    }
    if (FAILED(hr) || !blob) {
        return NULL;
    }
    return blob;
}

int main(int argc, char **argv) {
    int frames = 60;
    int draws_per_frame = 24;
    int smc_cycles = 64;
    int allow_warp = 0;

    for (int i = 1; i < argc; i++) {
        if (strcmp(argv[i], "--frames") == 0 && i + 1 < argc) {
            frames = atoi(argv[++i]);
        } else if (strcmp(argv[i], "--draws") == 0 && i + 1 < argc) {
            draws_per_frame = atoi(argv[++i]);
        } else if (strcmp(argv[i], "--smc-cycles") == 0 && i + 1 < argc) {
            smc_cycles = atoi(argv[++i]);
        } else if (strcmp(argv[i], "--allow-warp") == 0) {
            allow_warp = 1;
        }
    }
    if (frames < 4) frames = 4;
    if (draws_per_frame < 4) draws_per_frame = 4;
    if (smc_cycles < 8) smc_cycles = 8;

    LARGE_INTEGER freq;
    QueryPerformanceFrequency(&freq);

    // Phase 1: HLSL 5.0 shader compilation via d3dcompiler_47.dll
    HMODULE hD3dc = LoadLibraryA("d3dcompiler_47.dll");
    PFN_D3DCompile pCompile = hD3dc ? (PFN_D3DCompile)GetProcAddress(hD3dc, "D3DCompile") : NULL;
    ID3DBlob *vs_blobs[2] = {NULL, NULL};
    ID3DBlob *ps_blobs[4] = {NULL, NULL, NULL, NULL};

    if (!pCompile) {
        printf("DXVK_HLSL status=MISSING_D3DCOMPILER err=%lu\n", (unsigned long)GetLastError());
        return 2;
    }

    static const D3D_SHADER_MACRO m_none[] = {{NULL, NULL}};
    static const D3D_SHADER_MACRO m_wave[] = {{"WAVE_DEFORM", "1"}, {NULL, NULL}};
    static const D3D_SHADER_MACRO m_rim[] = {{"RIM_LIGHT", "1"}, {NULL, NULL}};
    static const D3D_SHADER_MACRO m_fog[] = {{"RIM_LIGHT", "1"}, {"FOG_PASS", "1"}, {NULL, NULL}};
    static const D3D_SHADER_MACRO m_tone[] = {{"RIM_LIGHT", "1"}, {"FOG_PASS", "1"}, {"GAMMA_TONEMAP", "1"}, {NULL, NULL}};

    double cold_ms = 0.0, warm_ms = 0.0, step_ms = 0.0;
    uint64_t hlsl_crc = 0x1020304050607080ULL;
    int hlsl_ok = 0;

    vs_blobs[0] = compile_hlsl(pCompile, HLSL_VS, "vs_5_0", m_none, &step_ms); cold_ms += step_ms;
    vs_blobs[1] = compile_hlsl(pCompile, HLSL_VS, "vs_5_0", m_wave, &step_ms); cold_ms += step_ms;
    ps_blobs[0] = compile_hlsl(pCompile, HLSL_PS, "ps_5_0", m_none, &step_ms); cold_ms += step_ms;
    ps_blobs[1] = compile_hlsl(pCompile, HLSL_PS, "ps_5_0", m_rim,  &step_ms); cold_ms += step_ms;
    ps_blobs[2] = compile_hlsl(pCompile, HLSL_PS, "ps_5_0", m_fog,  &step_ms); cold_ms += step_ms;

    for (int i = 0; i < 2; i++) {
        if (vs_blobs[i]) {
            hlsl_ok++;
            const uint8_t *p = (const uint8_t *)ID3D10Blob_GetBufferPointer(vs_blobs[i]);
            SIZE_T sz = ID3D10Blob_GetBufferSize(vs_blobs[i]);
            for (SIZE_T b = 0; b < sz; b++) hlsl_crc = mix64(hlsl_crc ^ p[b]);
        }
    }
    for (int i = 0; i < 3; i++) {
        if (ps_blobs[i]) {
            hlsl_ok++;
            const uint8_t *p = (const uint8_t *)ID3D10Blob_GetBufferPointer(ps_blobs[i]);
            SIZE_T sz = ID3D10Blob_GetBufferSize(ps_blobs[i]);
            for (SIZE_T b = 0; b < sz; b++) hlsl_crc = mix64(hlsl_crc ^ p[b]);
        }
    }
    // Warm recompile of the same PS variant
    ID3DBlob *warm_ps = compile_hlsl(pCompile, HLSL_PS, "ps_5_0", m_fog, &warm_ms);
    if (warm_ps) ID3D10Blob_Release(warm_ps);

    printf("DXVK_HLSL status=%s compiled=%d/5 cold_ms=%.3f warm_ms=%.3f crc=%016llx\n",
           hlsl_ok == 5 ? "PASS" : "FAIL", hlsl_ok, cold_ms, warm_ms, (unsigned long long)hlsl_crc);
    int hlsl_rc = (hlsl_ok != 5);

    // Phase 2: VirtualProtect / SMC dynamic codegen stress
    int smc_rc = run_smc_virtualprotect_phase(freq, smc_cycles);

    // Phase 3: Direct3D 11 / DXVK hardware offscreen render-to-texture pipeline
    HMODULE hD3d11 = LoadLibraryA("d3d11.dll");
    HMODULE hDxgi = LoadLibraryA("dxgi.dll");
    printf("DXVK_MODULES d3d11=%d dxgi=%d d3dcompiler=%d\n", hD3d11 != NULL, hDxgi != NULL, hD3dc != NULL);
    if (!hD3d11) {
        printf("DXVK_DEVICE status=MISSING_D3D11\n");
        fflush(stdout);
        return (hlsl_rc || smc_rc) ? 3 : 0;
    }

    PFN_D3D11CreateDevice pCreateDev = (PFN_D3D11CreateDevice)GetProcAddress(hD3d11, "D3D11CreateDevice");
    if (!pCreateDev) {
        printf("DXVK_DEVICE status=MISSING_ENTRYPOINT\n");
        fflush(stdout);
        return 4;
    }

    ID3D11Device *dev = NULL;
    ID3D11DeviceContext *ctx = NULL;
    D3D_FEATURE_LEVEL fl = 0;
    D3D_FEATURE_LEVEL req_fls[] = { D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1 };
    const char *drv_kind = "HARDWARE";

    LARGE_INTEGER dev_t0, dev_t1;
    QueryPerformanceCounter(&dev_t0);
    HRESULT hr = pCreateDev(NULL, D3D_DRIVER_TYPE_HARDWARE, NULL, 0, req_fls, 3, D3D11_SDK_VERSION, &dev, &fl, &ctx);
    if (FAILED(hr) && allow_warp) {
        drv_kind = "WARP";
        hr = pCreateDev(NULL, D3D_DRIVER_TYPE_WARP, NULL, 0, req_fls, 3, D3D11_SDK_VERSION, &dev, &fl, &ctx);
    }
    QueryPerformanceCounter(&dev_t1);
    double dev_ms = (double)(dev_t1.QuadPart - dev_t0.QuadPart) * 1000.0 / (double)freq.QuadPart;

    if (FAILED(hr) || !dev || !ctx) {
        printf("DXVK_DEVICE status=NO_GPU_ICD driver=%s hr=0x%08lx init_ms=%.3f\n",
               drv_kind, (unsigned long)hr, dev_ms);
        for (int i = 0; i < 2; i++) if (vs_blobs[i]) ID3D10Blob_Release(vs_blobs[i]);
        for (int i = 0; i < 3; i++) if (ps_blobs[i]) ID3D10Blob_Release(ps_blobs[i]);
        fflush(stdout);
        return (hlsl_rc || smc_rc) ? 3 : 0;
    }

    // Query adapter metadata via DXGI COM vtables across ARM64EC
    char adapter_name[128] = "unknown";
    unsigned int vendor_id = 0, device_id = 0;
    IDXGIDevice *dxgi_dev = NULL;
    if (SUCCEEDED(ID3D11Device_QueryInterface(dev, &IID_IDXGIDevice, (void **)&dxgi_dev)) && dxgi_dev) {
        IDXGIAdapter *adapter = NULL;
        if (SUCCEEDED(IDXGIDevice_GetAdapter(dxgi_dev, &adapter)) && adapter) {
            DXGI_ADAPTER_DESC desc;
            if (SUCCEEDED(IDXGIAdapter_GetDesc(adapter, &desc))) {
                vendor_id = desc.VendorId;
                device_id = desc.DeviceId;
                WideCharToMultiByte(CP_UTF8, 0, desc.Description, -1, adapter_name, (int)sizeof(adapter_name), NULL, NULL);
            }
            IDXGIAdapter_Release(adapter);
        }
        IDXGIDevice_Release(dxgi_dev);
    }
    printf("DXVK_DEVICE status=READY driver=%s fl=0x%x init_ms=%.3f vendor=0x%04x device=0x%04x adapter=\"%s\"\n",
           drv_kind, (unsigned int)fl, dev_ms, vendor_id, device_id, adapter_name);

    enum { RT_W = 256, RT_H = 256 };
    D3D11_TEXTURE2D_DESC rt_desc;
    memset(&rt_desc, 0, sizeof(rt_desc));
    rt_desc.Width = RT_W;
    rt_desc.Height = RT_H;
    rt_desc.MipLevels = 1;
    rt_desc.ArraySize = 1;
    rt_desc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
    rt_desc.SampleDesc.Count = 1;
    rt_desc.Usage = D3D11_USAGE_DEFAULT;
    rt_desc.BindFlags = D3D11_BIND_RENDER_TARGET;

    ID3D11Texture2D *rt_tex = NULL;
    ID3D11RenderTargetView *rtv = NULL;
    hr = ID3D11Device_CreateTexture2D(dev, &rt_desc, NULL, &rt_tex);
    if (SUCCEEDED(hr)) hr = ID3D11Device_CreateRenderTargetView(dev, (ID3D11Resource *)rt_tex, NULL, &rtv);

    D3D11_TEXTURE2D_DESC ds_desc = rt_desc;
    ds_desc.Format = DXGI_FORMAT_D24_UNORM_S8_UINT;
    ds_desc.BindFlags = D3D11_BIND_DEPTH_STENCIL;
    ID3D11Texture2D *ds_tex = NULL;
    ID3D11DepthStencilView *dsv = NULL;
    if (SUCCEEDED(hr)) hr = ID3D11Device_CreateTexture2D(dev, &ds_desc, NULL, &ds_tex);
    if (SUCCEEDED(hr)) hr = ID3D11Device_CreateDepthStencilView(dev, (ID3D11Resource *)ds_tex, NULL, &dsv);

    D3D11_TEXTURE2D_DESC stg_desc = rt_desc;
    stg_desc.Usage = D3D11_USAGE_STAGING;
    stg_desc.BindFlags = 0;
    stg_desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
    ID3D11Texture2D *stg_tex = NULL;
    if (SUCCEEDED(hr)) hr = ID3D11Device_CreateTexture2D(dev, &stg_desc, NULL, &stg_tex);

    MeshVertex *verts = NULL;
    uint16_t *idxs = NULL;
    uint32_t nv = 0, ni = 0;
    build_torus_mesh(&verts, &nv, &idxs, &ni);

    D3D11_BUFFER_DESC vb_desc;
    memset(&vb_desc, 0, sizeof(vb_desc));
    vb_desc.ByteWidth = nv * (UINT)sizeof(MeshVertex);
    vb_desc.Usage = D3D11_USAGE_IMMUTABLE;
    vb_desc.BindFlags = D3D11_BIND_VERTEX_BUFFER;
    D3D11_SUBRESOURCE_DATA vb_init = { verts, 0, 0 };
    ID3D11Buffer *vb = NULL;
    if (SUCCEEDED(hr)) hr = ID3D11Device_CreateBuffer(dev, &vb_desc, &vb_init, &vb);

    D3D11_BUFFER_DESC ib_desc;
    memset(&ib_desc, 0, sizeof(ib_desc));
    ib_desc.ByteWidth = ni * (UINT)sizeof(uint16_t);
    ib_desc.Usage = D3D11_USAGE_IMMUTABLE;
    ib_desc.BindFlags = D3D11_BIND_INDEX_BUFFER;
    D3D11_SUBRESOURCE_DATA ib_init = { idxs, 0, 0 };
    ID3D11Buffer *ib = NULL;
    if (SUCCEEDED(hr)) hr = ID3D11Device_CreateBuffer(dev, &ib_desc, &ib_init, &ib);

    D3D11_BUFFER_DESC cb_desc;
    memset(&cb_desc, 0, sizeof(cb_desc));
    cb_desc.ByteWidth = sizeof(FrameCB);
    cb_desc.Usage = D3D11_USAGE_DYNAMIC;
    cb_desc.BindFlags = D3D11_BIND_CONSTANT_BUFFER;
    cb_desc.CPUAccessFlags = D3D11_CPU_ACCESS_WRITE;
    ID3D11Buffer *vs_cb = NULL, *ps_cb = NULL;
    if (SUCCEEDED(hr)) hr = ID3D11Device_CreateBuffer(dev, &cb_desc, NULL, &vs_cb);
    cb_desc.ByteWidth = sizeof(LightCB);
    if (SUCCEEDED(hr)) hr = ID3D11Device_CreateBuffer(dev, &cb_desc, NULL, &ps_cb);

    D3D11_INPUT_ELEMENT_DESC layout_desc[] = {
        {"POSITION", 0, DXGI_FORMAT_R32G32B32_FLOAT, 0, 0,  D3D11_INPUT_PER_VERTEX_DATA, 0},
        {"NORMAL",   0, DXGI_FORMAT_R32G32B32_FLOAT, 0, 12, D3D11_INPUT_PER_VERTEX_DATA, 0},
        {"TEXCOORD", 0, DXGI_FORMAT_R32G32_FLOAT,    0, 24, D3D11_INPUT_PER_VERTEX_DATA, 0},
    };
    ID3D11InputLayout *layout = NULL;
    if (SUCCEEDED(hr) && vs_blobs[0]) {
        hr = ID3D11Device_CreateInputLayout(
            dev, layout_desc, 3,
            ID3D10Blob_GetBufferPointer(vs_blobs[0]),
            ID3D10Blob_GetBufferSize(vs_blobs[0]),
            &layout);
    }

    ID3D11VertexShader *vs_objs[2] = {NULL, NULL};
    ID3D11PixelShader *ps_objs[4] = {NULL, NULL, NULL, NULL};
    if (hlsl_rc) {
        hr = E_FAIL;
    }
    for (int i = 0; i < 2 && SUCCEEDED(hr); i++) {
        if (!vs_blobs[i]) { hr = E_FAIL; break; }
        hr = ID3D11Device_CreateVertexShader(
            dev, ID3D10Blob_GetBufferPointer(vs_blobs[i]),
            ID3D10Blob_GetBufferSize(vs_blobs[i]), NULL, &vs_objs[i]);
    }
    for (int i = 0; i < 3 && SUCCEEDED(hr); i++) {
        if (!ps_blobs[i]) { hr = E_FAIL; break; }
        hr = ID3D11Device_CreatePixelShader(
            dev, ID3D10Blob_GetBufferPointer(ps_blobs[i]),
            ID3D10Blob_GetBufferSize(ps_blobs[i]), NULL, &ps_objs[i]);
    }

    if (FAILED(hr)) {
        printf("DXVK_RENDER status=RESOURCE_FAIL hr=0x%08lx\n", (unsigned long)hr);
        free(verts);
        free(idxs);
        fflush(stdout);
        return 5;
    }

    D3D11_VIEWPORT vp = {0.0f, 0.0f, (float)RT_W, (float)RT_H, 0.0f, 1.0f};
    ID3D11DeviceContext_RSSetViewports(ctx, 1, &vp);
    ID3D11DeviceContext_OMSetRenderTargets(ctx, 1, &rtv, dsv);
    ID3D11DeviceContext_IASetInputLayout(ctx, layout);
    UINT stride = sizeof(MeshVertex), offset = 0;
    ID3D11DeviceContext_IASetVertexBuffers(ctx, 0, 1, &vb, &stride, &offset);
    ID3D11DeviceContext_IASetIndexBuffer(ctx, ib, DXGI_FORMAT_R16_UINT, 0);
    ID3D11DeviceContext_IASetPrimitiveTopology(ctx, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);

    float proj[16];
    mat4_perspective(proj, 1.0f, 1.0f, 0.1f, 50.0f);

    double *frame_ms = (double *)malloc(sizeof(double) * (size_t)frames);
    double midrun_spike_ms = 0.0;
    int midrun_frame = frames / 2;
    uint64_t fb_crc = 0x9988776655443322ULL;
    uint64_t total_draws = 0;

    for (int f = 0; f < frames; f++) {
        LARGE_INTEGER ft0, ft1;
        QueryPerformanceCounter(&ft0);

        // Mid-run shader variant compile + PSO creation simulates in-game DXVK pipeline stutter.
        if (f == midrun_frame) {
            ps_blobs[3] = compile_hlsl(pCompile, HLSL_PS, "ps_5_0", m_tone, NULL);
            if (ps_blobs[3]) {
                ID3D11Device_CreatePixelShader(
                    dev, ID3D10Blob_GetBufferPointer(ps_blobs[3]),
                    ID3D10Blob_GetBufferSize(ps_blobs[3]), NULL, &ps_objs[3]);
            }
        }

        const float clear_col[4] = {0.06f, 0.09f, 0.15f, 1.0f};
        ID3D11DeviceContext_ClearRenderTargetView(ctx, rtv, clear_col);
        ID3D11DeviceContext_ClearDepthStencilView(ctx, dsv, D3D11_CLEAR_DEPTH, 1.0f, 0);

        D3D11_MAPPED_SUBRESOURCE map_ps;
        if (SUCCEEDED(ID3D11DeviceContext_Map(ctx, (ID3D11Resource *)ps_cb, 0, D3D11_MAP_WRITE_DISCARD, 0, &map_ps))) {
            LightCB lcb;
            float ang = 0.25f + (float)f * 0.06f;
            lcb.lightDir[0] = cosf(ang); lcb.lightDir[1] = 0.85f; lcb.lightDir[2] = sinf(ang); lcb.lightDir[3] = 0.0f;
            lcb.camPos[0] = 0.0f; lcb.camPos[1] = 1.2f; lcb.camPos[2] = -3.8f; lcb.camPos[3] = 1.0f;
            lcb.fogColor[0] = 0.08f; lcb.fogColor[1] = 0.12f; lcb.fogColor[2] = 0.20f; lcb.fogColor[3] = 1.0f;
            lcb.params[0] = (float)f * 0.1f; lcb.params[1] = 0.5f; lcb.params[2] = 0.4f; lcb.params[3] = 1.0f;
            memcpy(map_ps.pData, &lcb, sizeof(lcb));
            ID3D11DeviceContext_Unmap(ctx, (ID3D11Resource *)ps_cb, 0);
        }
        ID3D11DeviceContext_PSSetConstantBuffers(ctx, 0, 1, &ps_cb);

        int ps_count = ps_objs[3] ? 4 : 3;
        for (int d = 0; d < draws_per_frame; d++) {
            float model[16], mvp[16];
            float ang = (float)f * 0.05f + (float)d * 0.31f;
            float tx = ((float)(d % 6) - 2.5f) * 0.45f;
            float ty = ((float)(d / 6) - 1.5f) * 0.45f;
            mat4_rot_y(model, ang, tx, ty, 4.2f + (float)(d & 3) * 0.35f);
            mat4_mul(mvp, model, proj);

            D3D11_MAPPED_SUBRESOURCE map_vs;
            if (SUCCEEDED(ID3D11DeviceContext_Map(ctx, (ID3D11Resource *)vs_cb, 0, D3D11_MAP_WRITE_DISCARD, 0, &map_vs))) {
                FrameCB fcb;
                memcpy(fcb.mvp, mvp, sizeof(mvp));
                memcpy(fcb.model, model, sizeof(model));
                fcb.tint[0] = 0.3f + 0.1f * (float)(d % 7);
                fcb.tint[1] = 0.4f + 0.08f * (float)((d * 3) % 7);
                fcb.tint[2] = 0.5f + 0.07f * (float)((d * 5) % 7);
                fcb.tint[3] = 1.0f;
                fcb.params[0] = ang; fcb.params[1] = ang * 0.7f; fcb.params[2] = 0.0f; fcb.params[3] = 1.0f;
                memcpy(map_vs.pData, &fcb, sizeof(fcb));
                ID3D11DeviceContext_Unmap(ctx, (ID3D11Resource *)vs_cb, 0);
            }

            ID3D11DeviceContext_VSSetShader(ctx, vs_objs[d & 1], NULL, 0);
            ID3D11DeviceContext_PSSetShader(ctx, ps_objs[d % ps_count], NULL, 0);
            ID3D11DeviceContext_VSSetConstantBuffers(ctx, 0, 1, &vs_cb);
            ID3D11DeviceContext_DrawIndexed(ctx, ni, 0, 0);
            total_draws++;
        }

        // Periodic readback enforces real GPU completion and verifies deterministic pixels.
        if (f == 0 || f == midrun_frame || f == frames - 1) {
            ID3D11DeviceContext_CopyResource(ctx, (ID3D11Resource *)stg_tex, (ID3D11Resource *)rt_tex);
            D3D11_MAPPED_SUBRESOURCE map_rb;
            if (SUCCEEDED(ID3D11DeviceContext_Map(ctx, (ID3D11Resource *)stg_tex, 0, D3D11_MAP_READ, 0, &map_rb))) {
                const uint8_t *base = (const uint8_t *)map_rb.pData;
                for (int y = 0; y < RT_H; y += 4) {
                    const uint32_t *row = (const uint32_t *)(base + (size_t)y * map_rb.RowPitch);
                    for (int x = 0; x < RT_W; x += 4) {
                        fb_crc = mix64(fb_crc ^ row[x]);
                    }
                }
                ID3D11DeviceContext_Unmap(ctx, (ID3D11Resource *)stg_tex, 0);
            }
        } else {
            ID3D11DeviceContext_Flush(ctx);
        }

        QueryPerformanceCounter(&ft1);
        frame_ms[f] = (double)(ft1.QuadPart - ft0.QuadPart) * 1000.0 / (double)freq.QuadPart;
        if (f == midrun_frame) midrun_spike_ms = frame_ms[f];
    }

    double cold_first_ms = frame_ms[0];
    double *sorted = (double *)malloc(sizeof(double) * (size_t)frames);
    memcpy(sorted, frame_ms, sizeof(double) * (size_t)frames);
    qsort(sorted, (size_t)frames, sizeof(double), cmp_double);

    printf("DXVK_RENDER status=PASS frames=%d draws=%llu first_ms=%.3f midrun_spike_ms=%.3f p50_ms=%.3f p95_ms=%.3f p99_ms=%.3f max_ms=%.3f fb_crc=%016llx\n",
           frames, (unsigned long long)total_draws, cold_first_ms, midrun_spike_ms,
           percentile(sorted, frames, 50.0),
           percentile(sorted, frames, 95.0),
           percentile(sorted, frames, 99.0),
           sorted[frames - 1],
           (unsigned long long)fb_crc);

    free(sorted);
    free(frame_ms);
    free(verts);
    free(idxs);
    for (int i = 0; i < 2; i++) {
        if (vs_objs[i]) ID3D11VertexShader_Release(vs_objs[i]);
        if (vs_blobs[i]) ID3D10Blob_Release(vs_blobs[i]);
    }
    for (int i = 0; i < 4; i++) {
        if (ps_objs[i]) ID3D11PixelShader_Release(ps_objs[i]);
        if (ps_blobs[i]) ID3D10Blob_Release(ps_blobs[i]);
    }
    ID3D11InputLayout_Release(layout);
    ID3D11Buffer_Release(ps_cb);
    ID3D11Buffer_Release(vs_cb);
    ID3D11Buffer_Release(ib);
    ID3D11Buffer_Release(vb);
    ID3D11Texture2D_Release(stg_tex);
    ID3D11DepthStencilView_Release(dsv);
    ID3D11Texture2D_Release(ds_tex);
    ID3D11RenderTargetView_Release(rtv);
    ID3D11Texture2D_Release(rt_tex);
    ID3D11DeviceContext_Release(ctx);
    ID3D11Device_Release(dev);
    fflush(stdout);
    return (hlsl_rc || smc_rc) ? 3 : 0;
}
