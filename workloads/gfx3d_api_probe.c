// Live Windows 3D Graphics API & Shader Compiler compatibility probe (D3DCompiler, OpenGL, D3D9, D3D11, Vulkan).
#define _WIN32_WINNT 0x0601
#include <windows.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

static inline uint64_t mix64(uint64_t x) {
    x ^= x >> 30; x *= 0xbf58476d1ce4e5b9ULL;
    x ^= x >> 27; x *= 0x94d049bb133111ebULL;
    return x ^ (x >> 31);
}

typedef struct ID3DBlobVtbl {
    HRESULT (__stdcall *QueryInterface)(void*, const void*, void**);
    ULONG   (__stdcall *AddRef)(void*);
    ULONG   (__stdcall *Release)(void*);
    void*   (__stdcall *GetBufferPointer)(void*);
    SIZE_T  (__stdcall *GetBufferSize)(void*);
} ID3DBlobVtbl;
typedef struct ID3DBlob { ID3DBlobVtbl *lpVtbl; } ID3DBlob;

typedef HRESULT (__stdcall *PFN_D3DCompile)(
    const void*, SIZE_T, const char*, const void*, void*,
    const char*, const char*, UINT, UINT, ID3DBlob**, ID3DBlob**);
typedef HRESULT (__stdcall *PFN_D3DDisassemble)(
    const void*, SIZE_T, UINT, const char*, ID3DBlob**);

static const char *HLSL_VS =
    "cbuffer CB : register(b0) { float4x4 mvp; float4x4 model; };\n"
    "struct VSIn  { float3 pos : POSITION; float3 nrm : NORMAL; float2 uv : TEXCOORD0; };\n"
    "struct VSOut { float4 pos : SV_POSITION; float3 wn : TEXCOORD0; float2 uv : TEXCOORD1; };\n"
    "VSOut main(VSIn i) {\n"
    "  VSOut o;\n"
    "  o.pos = mul(float4(i.pos, 1.0), mvp);\n"
    "  o.wn  = normalize(mul(float4(i.nrm, 0.0), model).xyz);\n"
    "  o.uv  = i.uv;\n"
    "  return o;\n"
    "}\n";

static const char *HLSL_PS =
    "cbuffer LightCB : register(b0) { float4 lightDir; float4 camPos; float4 albedo; };\n"
    "struct PSIn { float4 pos : SV_POSITION; float3 wn : TEXCOORD0; float2 uv : TEXCOORD1; };\n"
    "float4 main(PSIn i) : SV_TARGET {\n"
    "  float3 N = normalize(i.wn);\n"
    "  float3 L = normalize(lightDir.xyz);\n"
    "  float3 H = normalize(L + normalize(camPos.xyz));\n"
    "  float diff = saturate(dot(N, L));\n"
    "  float spec = pow(saturate(dot(N, H)), 32.0) * 0.6;\n"
    "  float chk = fmod(floor(i.uv.x * 8.0) + floor(i.uv.y * 8.0), 2.0);\n"
    "  float3 col = albedo.rgb * (0.2 + 0.8 * diff) * (0.75 + 0.25 * chk) + spec;\n"
    "  return float4(col, 1.0);\n"
    "}\n";

int main(void) {
    LARGE_INTEGER freq, t0, t1;
    QueryPerformanceFrequency(&freq);

    // 1. D3DCompiler HLSL VS_5_0 + PS_5_0 compilation & disassembly
    HMODULE hD3dc = LoadLibraryA("d3dcompiler_47.dll");
    if (hD3dc) {
        PFN_D3DCompile pCompile = (PFN_D3DCompile)GetProcAddress(hD3dc, "D3DCompile");
        PFN_D3DDisassemble pDis = (PFN_D3DDisassemble)GetProcAddress(hD3dc, "D3DDisassemble");
        if (pCompile) {
            QueryPerformanceCounter(&t0);
            uint64_t crc = 0;
            SIZE_T vs_sz = 0, ps_sz = 0, dis_sz = 0;
            int ok_cnt = 0;
            for (int r = 0; r < 10; r++) {
                ID3DBlob *vs = NULL, *ps = NULL, *err = NULL, *dis = NULL;
                HRESULT hr1 = pCompile(HLSL_VS, strlen(HLSL_VS), "vs.hlsl", NULL, NULL, "main", "vs_5_0", 0, 0, &vs, &err);
                if (err) err->lpVtbl->Release(err), err = NULL;
                HRESULT hr2 = pCompile(HLSL_PS, strlen(HLSL_PS), "ps.hlsl", NULL, NULL, "main", "ps_5_0", 0, 0, &ps, &err);
                if (err) err->lpVtbl->Release(err), err = NULL;
                if (SUCCEEDED(hr1) && vs && SUCCEEDED(hr2) && ps) {
                    ok_cnt++;
                    vs_sz = vs->lpVtbl->GetBufferSize(vs);
                    ps_sz = ps->lpVtbl->GetBufferSize(ps);
                    const uint8_t *b1 = (const uint8_t *)vs->lpVtbl->GetBufferPointer(vs);
                    const uint8_t *b2 = (const uint8_t *)ps->lpVtbl->GetBufferPointer(ps);
                    for (SIZE_T i = 0; i < vs_sz; i++) crc = mix64(crc ^ b1[i]);
                    for (SIZE_T i = 0; i < ps_sz; i++) crc = mix64(crc ^ b2[i]);
                    if (r == 0 && pDis && SUCCEEDED(pDis(b2, ps_sz, 0, NULL, &dis)) && dis) {
                        dis_sz = dis->lpVtbl->GetBufferSize(dis);
                        dis->lpVtbl->Release(dis);
                    }
                }
                if (vs) vs->lpVtbl->Release(vs);
                if (ps) ps->lpVtbl->Release(ps);
            }
            QueryPerformanceCounter(&t1);
            double ms = (double)(t1.QuadPart - t0.QuadPart) * 1000.0 / (double)freq.QuadPart;
            printf("GFX3D_D3DCOMPILER ok=%d/10 vs_bytes=%zu ps_bytes=%zu dis_bytes=%zu ms=%.3f crc=%016llx\n",
                   ok_cnt, vs_sz, ps_sz, dis_sz, ms, (unsigned long long)crc);
        }
    } else {
        printf("GFX3D_D3DCOMPILER load_err=%lu\n", (unsigned long)GetLastError());
    }

    // 2. OpenGL32 + GDI DIBSection probe
    HMODULE hGl = LoadLibraryA("opengl32.dll");
    printf("GFX3D_OPENGL32 loaded=%d\n", hGl != NULL);
    if (hGl) {
        HDC memdc = CreateCompatibleDC(NULL);
        BITMAPINFO bmi;
        memset(&bmi, 0, sizeof(bmi));
        bmi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
        bmi.bmiHeader.biWidth = 64;
        bmi.bmiHeader.biHeight = -64;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        void *bits = NULL;
        HBITMAP bmp = CreateDIBSection(memdc, &bmi, DIB_RGB_COLORS, &bits, NULL, 0);
        HGDIOBJ old = SelectObject(memdc, bmp);
        PIXELFORMATDESCRIPTOR pfd;
        memset(&pfd, 0, sizeof(pfd));
        pfd.nSize = sizeof(pfd);
        pfd.nVersion = 1;
        pfd.dwFlags = PFD_DRAW_TO_BITMAP | PFD_SUPPORT_OPENGL;
        pfd.iPixelType = PFD_TYPE_RGBA;
        pfd.cColorBits = 32;
        pfd.cDepthBits = 24;
        int pf = ChoosePixelFormat(memdc, &pfd);
        int spf = pf ? SetPixelFormat(memdc, pf, &pfd) : 0;
        typedef HGLRC (__stdcall *PFN_wglCreateContext)(HDC);
        typedef BOOL  (__stdcall *PFN_wglMakeCurrent)(HDC, HGLRC);
        typedef BOOL  (__stdcall *PFN_wglDeleteContext)(HGLRC);
        typedef const unsigned char* (__stdcall *PFN_glGetString)(unsigned int);
        PFN_wglCreateContext pCreate = (PFN_wglCreateContext)GetProcAddress(hGl, "wglCreateContext");
        PFN_wglMakeCurrent pMake = (PFN_wglMakeCurrent)GetProcAddress(hGl, "wglMakeCurrent");
        PFN_wglDeleteContext pDel = (PFN_wglDeleteContext)GetProcAddress(hGl, "wglDeleteContext");
        PFN_glGetString pGetStr = (PFN_glGetString)GetProcAddress(hGl, "glGetString");
        HGLRC rc = (spf && pCreate) ? pCreate(memdc) : NULL;
        const char *renderer = "none";
        if (rc && pMake && pMake(memdc, rc)) {
            if (pGetStr) {
                const unsigned char *s = pGetStr(0x1F01); // GL_RENDERER
                if (s) renderer = (const char *)s;
            }
            pMake(NULL, NULL);
        }
        printf("GFX3D_WGL pf=%d spf=%d ctx=%d renderer=%s\n", pf, spf, rc != NULL, renderer);
        if (rc && pDel) pDel(rc);
        SelectObject(memdc, old);
        if (bmp) DeleteObject(bmp);
        DeleteDC(memdc);
    }

    // 3. D3D9 / D3D11 / Vulkan loader probes
    HMODULE hD3d9 = LoadLibraryA("d3d9.dll");
    HMODULE hD3d11 = LoadLibraryA("d3d11.dll");
    HMODULE hVk = LoadLibraryA("vulkan-1.dll");
    printf("GFX3D_LOADERS d3d9=%d d3d11=%d vulkan=%d\n", hD3d9 != NULL, hD3d11 != NULL, hVk != NULL);
    if (hD3d11) {
        typedef HRESULT (__stdcall *PFN_D3D11CreateDevice)(
            void*, int, HMODULE, UINT, const UINT*, UINT, UINT, void**, UINT*, void**);
        PFN_D3D11CreateDevice pCreate = (PFN_D3D11CreateDevice)GetProcAddress(hD3d11, "D3D11CreateDevice");
        if (pCreate) {
            void *dev = NULL, *ctx = NULL;
            UINT fl = 0;
            // D3D_DRIVER_TYPE_HARDWARE = 1, D3D_DRIVER_TYPE_WARP = 5, D3D11_SDK_VERSION = 7
            HRESULT hr_hw = pCreate(NULL, 1, NULL, 0, NULL, 0, 7, &dev, &fl, &ctx);
            printf("GFX3D_D3D11 hw_hr=0x%08lx fl=0x%x\n", (unsigned long)hr_hw, fl);
            if (ctx) { typedef ULONG (__stdcall *Rel)(void*); ((Rel)(*(void***)ctx)[2])(ctx); }
            if (dev) { typedef ULONG (__stdcall *Rel)(void*); ((Rel)(*(void***)dev)[2])(dev); }
            dev = ctx = NULL; fl = 0;
            HRESULT hr_warp = pCreate(NULL, 5, NULL, 0, NULL, 0, 7, &dev, &fl, &ctx);
            printf("GFX3D_D3D11 warp_hr=0x%08lx fl=0x%x\n", (unsigned long)hr_warp, fl);
            if (ctx) { typedef ULONG (__stdcall *Rel)(void*); ((Rel)(*(void***)ctx)[2])(ctx); }
            if (dev) { typedef ULONG (__stdcall *Rel)(void*); ((Rel)(*(void***)dev)[2])(dev); }
        }
    }
    fflush(stdout);
    return 0;
}
