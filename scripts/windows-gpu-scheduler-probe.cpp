// Read-only WDDM scheduling capability query. Run in the Windows game VM.
#include <windows.h>
#include <dxgi1_4.h>
#include <d3dkmthk.h>
#include <wrl/client.h>
#include <cstdio>

using Microsoft::WRL::ComPtr;

int main() {
    wchar_t enabled[2]{};
    if (GetEnvironmentVariableW(L"VICTORY_WINDOWS_XMEM_TEST", enabled, 2) != 1 || enabled[0] != L'1') {
        puts("Set VICTORY_WINDOWS_XMEM_TEST=1 inside the Windows game VM.");
        return 2;
    }
    ComPtr<IDXGIFactory4> factory;
    if (FAILED(CreateDXGIFactory1(IID_PPV_ARGS(&factory)))) return 3;
    bool found = false;
    puts("[");
    for (UINT i = 0;; ++i) {
        ComPtr<IDXGIAdapter1> adapter;
        if (factory->EnumAdapters1(i, &adapter) == DXGI_ERROR_NOT_FOUND) break;
        DXGI_ADAPTER_DESC1 desc{};
        if (FAILED(adapter->GetDesc1(&desc))) return 4;
        if (desc.VendorId != 0x1002) continue;
        D3DKMT_OPENADAPTERFROMLUID open{};
        open.AdapterLuid = desc.AdapterLuid;
        NTSTATUS status = D3DKMTOpenAdapterFromLuid(&open);
        if (status < 0) { printf("open_status=%08lx\n", status); return 5; }
        D3DKMT_WDDM_2_7_CAPS caps{};
        D3DKMT_QUERYADAPTERINFO query{};
        query.hAdapter = open.hAdapter;
        query.Type = KMTQAITYPE_WDDM_2_7_CAPS;
        query.pPrivateDriverData = &caps;
        query.PrivateDriverDataSize = sizeof(caps);
        status = D3DKMTQueryAdapterInfo(&query);
        if (found) puts(",");
        printf("{\"adapter\":\"%ls\",\"vendor\":%u,\"device\":%u,"
               "\"query_status\":%ld,\"raw_caps\":%u,\"supported\":%u,"
               "\"enabled\":%u,\"default_enabled\":%u}\n",
               desc.Description, desc.VendorId, desc.DeviceId, status, caps.Value,
               caps.HwSchSupported, caps.HwSchEnabled, caps.HwSchEnabledByDefault);
        D3DKMT_CLOSEADAPTER close{open.hAdapter};
        D3DKMTCloseAdapter(&close);
        if (status < 0) return 6;
        found = true;
    }
    puts("]");
    return found ? 0 : 7;
}
