// Synthetic shared-memory and remapping probe. Run only in the Windows game VM.
#include <windows.h>
#include <d3d12.h>
#include <d3dcompiler.h>
#include <wrl/client.h>
#include <cstdio>
#include <cstring>
using Microsoft::WRL::ComPtr;
static void check(HRESULT hr,const char* what){if(FAILED(hr)){printf("failed=%s hr=%08lx\n",what,hr);throw hr;}}
static void transition(ID3D12GraphicsCommandList* cmd,ID3D12Resource* resource,D3D12_RESOURCE_STATES from,D3D12_RESOURCE_STATES to){D3D12_RESOURCE_BARRIER b{};b.Type=D3D12_RESOURCE_BARRIER_TYPE_TRANSITION;b.Transition.pResource=resource;b.Transition.StateBefore=from;b.Transition.StateAfter=to;b.Transition.Subresource=D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES;cmd->ResourceBarrier(1,&b);}
int main(){
 setvbuf(stdout,nullptr,_IONBF,0);
 wchar_t enabled[2]{};
 if(GetEnvironmentVariableW(L"VICTORY_WINDOWS_XMEM_TEST",enabled,2)!=1 || enabled[0]!=L'1'){
  puts("Set VICTORY_WINDOWS_XMEM_TEST=1 inside the Windows test VM to run this probe.");return 2;
 }
 try{
 HMODULE module=LoadLibraryW(L"d3d12.dll");if(!module){printf("load_error=%lu\n",GetLastError());return 1;}
 wchar_t filename[MAX_PATH]{};GetModuleFileNameW(module,filename,MAX_PATH);wprintf(L"d3d12_module=%s\n",filename);
 auto create=(PFN_D3D12_CREATE_DEVICE)GetProcAddress(module,"D3D12CreateDevice");if(!create)return 2;
 ComPtr<ID3D12Device13> d;check(create(nullptr,D3D_FEATURE_LEVEL_12_0,IID_PPV_ARGS(&d)),"device13");
 D3D12_FEATURE_DATA_SHADER_MODEL sm{D3D_SHADER_MODEL_6_6};HRESULT support=d->CheckFeatureSupport(D3D12_FEATURE_SHADER_MODEL,&sm,sizeof(sm));printf("shader_model_hr=%08lx max=%x\n",support,sm.HighestShaderModel);
 constexpr SIZE_T page=65536,size=2*page;
 HANDLE section=CreateFileMappingW(INVALID_HANDLE_VALUE,nullptr,PAGE_READWRITE|SEC_COMMIT,0,(DWORD)size,nullptr);if(!section)return 3;
 void* address=VirtualAlloc2(GetCurrentProcess(),nullptr,size,MEM_RESERVE|MEM_RESERVE_PLACEHOLDER,PAGE_NOACCESS,nullptr,0);if(!address)return 4;
 if(!VirtualFree(address,page,MEM_RELEASE|MEM_PRESERVE_PLACEHOLDER))return 5;
 if(MapViewOfFile3(section,GetCurrentProcess(),address,page,page,MEM_REPLACE_PLACEHOLDER,PAGE_READWRITE,nullptr,0)!=address)return 6;
 if(MapViewOfFile3(section,GetCurrentProcess(),(char*)address+page,0,page,MEM_REPLACE_PLACEHOLDER,PAGE_READWRITE,nullptr,0)!=(char*)address+page)return 7;
 
 void* original=VirtualAlloc2(GetCurrentProcess(),nullptr,size,MEM_RESERVE|MEM_RESERVE_PLACEHOLDER,PAGE_NOACCESS,nullptr,0);if(!original)return 8;
 void* mirror=MapViewOfFile3(section,GetCurrentProcess(),original,0,size,MEM_REPLACE_PLACEHOLDER,PAGE_READWRITE,nullptr,0);if(mirror!=original)return 8;
 HANDLE replacement=CreateFileMappingW(INVALID_HANDLE_VALUE,nullptr,PAGE_READWRITE|SEC_COMMIT,0,(DWORD)size,nullptr);if(!replacement)return 8;

 *(UINT*)address=0x12345678;*(UINT*)((char*)address+page)=0x76543210;
 ComPtr<ID3D12Heap> heap;HRESULT imported=d->OpenExistingHeapFromAddress1(address,size,IID_PPV_ARGS(&heap));printf("reversed_views_import=%08lx\n",imported);check(imported,"import");
 D3D12_RESOURCE_DESC bd{};bd.Dimension=D3D12_RESOURCE_DIMENSION_BUFFER;bd.Width=size;bd.Height=1;bd.DepthOrArraySize=1;bd.MipLevels=1;bd.SampleDesc.Count=1;bd.Layout=D3D12_TEXTURE_LAYOUT_ROW_MAJOR;bd.Flags=D3D12_RESOURCE_FLAG_ALLOW_CROSS_ADAPTER|D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
 ComPtr<ID3D12Resource> buffer;check(d->CreatePlacedResource(heap.Get(),0,&bd,D3D12_RESOURCE_STATE_COMMON,nullptr,IID_PPV_ARGS(&buffer)),"placed buffer");
 bd.Width=65536;bd.Flags=D3D12_RESOURCE_FLAG_NONE;D3D12_HEAP_PROPERTIES hp{};hp.Type=D3D12_HEAP_TYPE_READBACK;ComPtr<ID3D12Resource> readback;check(d->CreateCommittedResource(&hp,D3D12_HEAP_FLAG_NONE,&bd,D3D12_RESOURCE_STATE_COPY_DEST,nullptr,IID_PPV_ARGS(&readback)),"readback");
 hp.Type=D3D12_HEAP_TYPE_UPLOAD;ComPtr<ID3D12Resource> upload;check(d->CreateCommittedResource(&hp,D3D12_HEAP_FLAG_NONE,&bd,D3D12_RESOURCE_STATE_GENERIC_READ,nullptr,IID_PPV_ARGS(&upload)),"upload");
 void* p=nullptr;check(upload->Map(0,nullptr,&p),"map upload");((UINT*)p)[0]=0xabcd1234;((UINT*)p)[1]=0xbeef5678;upload->Unmap(0,nullptr);
 D3D12_COMMAND_QUEUE_DESC qd{};ComPtr<ID3D12CommandQueue> q;check(d->CreateCommandQueue(&qd,IID_PPV_ARGS(&q)),"queue");ComPtr<ID3D12CommandAllocator> a;check(d->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT,IID_PPV_ARGS(&a)),"allocator");ComPtr<ID3D12GraphicsCommandList> cmd;check(d->CreateCommandList(0,D3D12_COMMAND_LIST_TYPE_DIRECT,a.Get(),nullptr,IID_PPV_ARGS(&cmd)),"list");
 transition(cmd.Get(),buffer.Get(),D3D12_RESOURCE_STATE_COMMON,D3D12_RESOURCE_STATE_COPY_SOURCE);cmd->CopyBufferRegion(readback.Get(),0,buffer.Get(),0,4);cmd->CopyBufferRegion(readback.Get(),4,buffer.Get(),page,4);
 transition(cmd.Get(),buffer.Get(),D3D12_RESOURCE_STATE_COPY_SOURCE,D3D12_RESOURCE_STATE_COPY_DEST);cmd->CopyBufferRegion(buffer.Get(),0,upload.Get(),0,4);cmd->CopyBufferRegion(buffer.Get(),page,upload.Get(),4,4);
 transition(cmd.Get(),buffer.Get(),D3D12_RESOURCE_STATE_COPY_DEST,D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
 const char* shader="RWByteAddressBuffer b:register(u0);[numthreads(1,1,1)] void main(){b.Store(0,b.Load(0)^0xffffffff);b.Store(65536,b.Load(65536)^0xffffffff);}";
 ComPtr<ID3DBlob> code,errors;check(D3DCompile(shader,strlen(shader),nullptr,nullptr,nullptr,"main","cs_5_1",D3DCOMPILE_OPTIMIZATION_LEVEL3,0,&code,&errors),"compute compile");
 D3D12_ROOT_PARAMETER param{};param.ParameterType=D3D12_ROOT_PARAMETER_TYPE_UAV;param.Descriptor.ShaderRegister=0;
 D3D12_ROOT_SIGNATURE_DESC rd{};rd.NumParameters=1;rd.pParameters=&param;
 ComPtr<ID3DBlob> serialized;auto serialize=(PFN_D3D12_SERIALIZE_ROOT_SIGNATURE)GetProcAddress(module,"D3D12SerializeRootSignature");if(!serialize)return 12;
 check(serialize(&rd,D3D_ROOT_SIGNATURE_VERSION_1,&serialized,&errors),"serialize root");
 ComPtr<ID3D12RootSignature> root;check(d->CreateRootSignature(0,serialized->GetBufferPointer(),serialized->GetBufferSize(),IID_PPV_ARGS(&root)),"root");
 D3D12_COMPUTE_PIPELINE_STATE_DESC pd{};pd.pRootSignature=root.Get();pd.CS={code->GetBufferPointer(),code->GetBufferSize()};ComPtr<ID3D12PipelineState> pso;check(d->CreateComputePipelineState(&pd,IID_PPV_ARGS(&pso)),"compute pso");
 cmd->SetComputeRootSignature(root.Get());cmd->SetPipelineState(pso.Get());cmd->SetComputeRootUnorderedAccessView(0,buffer->GetGPUVirtualAddress());cmd->Dispatch(1,1,1);
 transition(cmd.Get(),buffer.Get(),D3D12_RESOURCE_STATE_UNORDERED_ACCESS,D3D12_RESOURCE_STATE_COMMON);check(cmd->Close(),"close");
 // Change the title's address before submitting: the GPU must keep the old
 // physical pages via its independent mirror, not follow this new mapping.
 if(!UnmapViewOfFile2(GetCurrentProcess(),original,MEM_PRESERVE_PLACEHOLDER))return 13;
 mirror=MapViewOfFile3(replacement,GetCurrentProcess(),original,0,size,MEM_REPLACE_PLACEHOLDER,PAGE_READWRITE,nullptr,0);if(mirror!=original)return 14;
 *(UINT*)mirror=0x11223344;*(UINT*)((char*)mirror+page)=0x55667788;
 CloseHandle(section);section=nullptr;

 ComPtr<ID3D12Fence> fence;check(d->CreateFence(0,D3D12_FENCE_FLAG_NONE,IID_PPV_ARGS(&fence)),"fence");ID3D12CommandList* cmds[]={cmd.Get()};q->ExecuteCommandLists(1,cmds);check(q->Signal(fence.Get(),1),"signal");HANDLE event=CreateEvent(nullptr,FALSE,FALSE,nullptr);check(fence->SetEventOnCompletion(1,event),"event");DWORD wait=WaitForSingleObject(event,10000);CloseHandle(event);if(wait!=WAIT_OBJECT_0)return 9;
 check(readback->Map(0,nullptr,&p),"map readback");bool okay=((UINT*)p)[0]==0x12345678&&((UINT*)p)[1]==0x76543210&&*(UINT*)address==0x5432edcb&&*(UINT*)((char*)address+page)==0x4110a987&&*(UINT*)mirror==0x11223344&&*(UINT*)((char*)mirror+page)==0x55667788;
 printf("cpu_to_gpu=%08x,%08x compute_to_cpu_without_copyback=%08x,%08x result=%s\n",((UINT*)p)[0],((UINT*)p)[1],*(UINT*)address,*(UINT*)((char*)address+page),okay?"PASS":"FAIL");readback->Unmap(0,nullptr);
 printf("original_address_remapped_before_submit=YES old_section_handle_closed=YES replacement_contents_unchanged=%s\n",okay?"PASS":"FAIL");buffer.Reset();heap.Reset();UnmapViewOfFile(mirror);UnmapViewOfFile(address);UnmapViewOfFile((char*)address+page);CloseHandle(replacement);return okay?0:10;
 }catch(HRESULT){return 11;}
}
