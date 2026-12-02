// Read-only DXGI desktop-duplication observer. Run in the interactive console.
#include <windows.h>
#include <d3d11.h>
#include <dxgi1_2.h>
#include <wrl/client.h>
#include <cstdio>
#include <cstdint>
#include <cstdlib>
using Microsoft::WRL::ComPtr;
int main(int argc, char** argv) {
    SetProcessDPIAware();
    const int seconds = argc > 1 ? atoi(argv[1]) : 30;
    ComPtr<IDXGIFactory1> factory;
    HRESULT hr = CreateDXGIFactory1(IID_PPV_ARGS(&factory));
    if (FAILED(hr)) return 1;
    for (UINT a = 0; ; ++a) {
        ComPtr<IDXGIAdapter1> adapter;
        if (factory->EnumAdapters1(a, &adapter) == DXGI_ERROR_NOT_FOUND) break;
        DXGI_ADAPTER_DESC1 ad{}; adapter->GetDesc1(&ad);
        for (UINT o = 0; ; ++o) {
            ComPtr<IDXGIOutput> output;
            if (adapter->EnumOutputs(o, &output) == DXGI_ERROR_NOT_FOUND) break;
            DXGI_OUTPUT_DESC od{}; output->GetDesc(&od);
            if (!od.AttachedToDesktop) continue;
            fwprintf(stderr, L"adapter=%s vendor=%u device=%u output=%s rect=%ld,%ld,%ld,%ld\n", ad.Description, ad.VendorId, ad.DeviceId, od.DeviceName, od.DesktopCoordinates.left, od.DesktopCoordinates.top, od.DesktopCoordinates.right, od.DesktopCoordinates.bottom);
            ComPtr<ID3D11Device> device;
            ComPtr<ID3D11DeviceContext> context;
            hr = D3D11CreateDevice(adapter.Get(), D3D_DRIVER_TYPE_UNKNOWN, nullptr, 0, nullptr, 0, D3D11_SDK_VERSION, &device, nullptr, &context);
            if (FAILED(hr)) { fprintf(stderr,"create device %08lx\n",hr); continue; }
            ComPtr<IDXGIOutput1> output1; output.As(&output1);
            ComPtr<IDXGIOutputDuplication> duplication;
            hr = output1->DuplicateOutput(device.Get(), &duplication);
            if (FAILED(hr)) { fprintf(stderr,"duplicate output %08lx\n",hr); continue; }
            DXGI_OUTDUPL_DESC dd{}; duplication->GetDesc(&dd);
            fprintf(stderr,"mode=%ux%u refresh=%u/%u\n",dd.ModeDesc.Width,dd.ModeDesc.Height,dd.ModeDesc.RefreshRate.Numerator,dd.ModeDesc.RefreshRate.Denominator);
            if (dd.ModeDesc.Width != 1920 || dd.ModeDesc.Height != 1080) return 2;
            D3D11_TEXTURE2D_DESC td{};
            td.Width=256; td.Height=256; td.MipLevels=1; td.ArraySize=1;
            td.Format=dd.ModeDesc.Format; td.SampleDesc.Count=1;
            td.Usage=D3D11_USAGE_STAGING; td.CPUAccessFlags=D3D11_CPU_ACCESS_READ;
            ComPtr<ID3D11Texture2D> staging;
            hr=device->CreateTexture2D(&td,nullptr,&staging);
            if(FAILED(hr)) return 3;
            LARGE_INTEGER frequency,start,now; QueryPerformanceFrequency(&frequency); QueryPerformanceCounter(&start);
            fprintf(stderr,"qpc_frequency=%lld\n",frequency.QuadPart);
            printf("observed_seconds,display_qpc,accumulated_frames,roi_hash\n");
            unsigned events=0,changed=0; uint64_t previous=0;
            for(;;) {
                QueryPerformanceCounter(&now);
                if (double(now.QuadPart-start.QuadPart)/frequency.QuadPart >= seconds) break;
                DXGI_OUTDUPL_FRAME_INFO info{}; ComPtr<IDXGIResource> frame;
                hr=duplication->AcquireNextFrame(100,&info,&frame);
                if(hr==DXGI_ERROR_WAIT_TIMEOUT) continue;
                if(FAILED(hr)) {fprintf(stderr,"acquire %08lx\n",hr);return 4;}
                if(info.LastPresentTime.QuadPart && info.AccumulatedFrames) {
                    ComPtr<ID3D11Texture2D> texture; frame.As(&texture);
                    D3D11_BOX box{832,412,0,1088,668,1};
                    context->CopySubresourceRegion(staging.Get(),0,0,0,0,texture.Get(),0,&box);
                    D3D11_MAPPED_SUBRESOURCE mapped{};
                    hr=context->Map(staging.Get(),0,D3D11_MAP_READ,0,&mapped);
                    if(FAILED(hr)) {duplication->ReleaseFrame();return 5;}
                    uint64_t hash=14695981039346656037ull;
                    for(unsigned y=0;y<256;y+=4) for(unsigned x=0;x<256;x+=4) {
                        hash ^= *reinterpret_cast<const uint32_t*>(static_cast<const char*>(mapped.pData)+y*mapped.RowPitch+x*4);
                        hash *= 1099511628211ull;
                    }
                    context->Unmap(staging.Get(),0);
                    QueryPerformanceCounter(&now);
                    printf("%.9f,%lld,%u,%016llx\n",double(now.QuadPart-start.QuadPart)/frequency.QuadPart,info.LastPresentTime.QuadPart,info.AccumulatedFrames,hash);
                    ++events; changed += hash != previous; previous=hash;
                }
                duplication->ReleaseFrame();
            }
            fprintf(stderr,"events=%u changed_center=%u duration=%d\n",events,changed,seconds);
            return 0;
        }
    }
    fprintf(stderr,"No usable desktop duplication output\n");
    return 6;
}
