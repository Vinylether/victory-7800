// Synthetic upload-heap budget/fallback reproducer. Run only in the game VM.
#include <windows.h>
#include <d3d12.h>
#include <wrl/client.h>
#include <cstdio>
#include <vector>
#include <string>
using Microsoft::WRL::ComPtr;

static DWORD WINAPI watchdog(void* done) {
    if (WaitForSingleObject(static_cast<HANDLE>(done), 20000) != WAIT_OBJECT_0) {
        std::puts("TIMEOUT: upload allocation or release stopped making progress");
        ExitProcess(124);
    }
    return 0;
}

int main() {
    char enabled[8]{};
    if (!GetEnvironmentVariableA("VICTORY_WINDOWS_XMEM_TEST", enabled, sizeof(enabled)) ||
            std::string(enabled) != "1") return 2;
    setvbuf(stdout, nullptr, _IONBF, 0);
    wchar_t path[MAX_PATH]{};
    GetModuleFileNameW(nullptr, path, MAX_PATH);
    std::wstring library(path);
    library.resize(library.find_last_of(L"\\/") + 1);
    library += L"d3d12.dll";
    HMODULE module = LoadLibraryExW(library.c_str(), nullptr,
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS);
    if (!module) return 3;
    auto create = reinterpret_cast<PFN_D3D12_CREATE_DEVICE>(GetProcAddress(module, "D3D12CreateDevice"));
    if (!create) return 4;
    HANDLE done = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    if (!done) return 5;
    HANDLE timer = CreateThread(nullptr, 0, watchdog, done, 0, nullptr);
    if (!timer) { CloseHandle(done); return 5; }
    ComPtr<ID3D12Device> device;
    HRESULT hr = create(nullptr, D3D_FEATURE_LEVEL_12_0, IID_PPV_ARGS(&device));
    if (FAILED(hr)) { std::printf("device=%08lx\n", hr); ExitProcess(6); }
    D3D12_HEAP_PROPERTIES heap{};
    heap.Type = D3D12_HEAP_TYPE_UPLOAD;
    D3D12_RESOURCE_DESC desc{};
    desc.Dimension = D3D12_RESOURCE_DIMENSION_BUFFER;
    desc.Width = 256ull << 20;
    desc.Height = desc.DepthOrArraySize = desc.MipLevels = desc.SampleDesc.Count = 1;
    desc.Layout = D3D12_TEXTURE_LAYOUT_ROW_MAJOR;
    std::vector<ComPtr<ID3D12Resource>> buffers;
    for (unsigned i = 0; i != 16; ++i) {
        std::printf("allocate=%u held_mib=%u\n", i, i * 256);
        ComPtr<ID3D12Resource> buffer;
        hr = device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc,
                D3D12_RESOURCE_STATE_GENERIC_READ, nullptr, IID_PPV_ARGS(&buffer));
        if (FAILED(hr)) { std::printf("allocation=%08lx\n", hr); ExitProcess(7); }
        void* data = nullptr;
        hr = buffer->Map(0, nullptr, &data);
        if (FAILED(hr) || !data) ExitProcess(8);
        *static_cast<unsigned*>(data) = 0x12340000u + i;
        buffer->Unmap(0, nullptr);
        buffers.push_back(buffer);
    }
    for (unsigned i = 0; i != buffers.size(); ++i) {
        void* data = nullptr;
        hr = buffers[i]->Map(0, nullptr, &data);
        if (FAILED(hr) || !data || *static_cast<unsigned*>(data) != 0x12340000u + i) ExitProcess(9);
        buffers[i]->Unmap(0, nullptr);
    }
    std::puts("release=begin");
    buffers.clear();
    device.Reset();
    SetEvent(done);
    WaitForSingleObject(timer, INFINITE);
    CloseHandle(timer);
    CloseHandle(done);
    std::puts("upload_budget_fallback=PASS contents=PASS release=PASS");
    return 0;
}
