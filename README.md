# victory-7800

面向 Radeon PRO W7800 / Windows KVM 的 VIctory 优化，基于 foxhound 源码快照。配置保留原生 **1920×1080、Series X、草地 1.25、LOD 1.5、纹理更新预算 12**，使用 PC FSR 3.1.6 原生尺寸抗锯齿和 FSR 插帧。

修复了动态命令列表中 AMD raw descriptor 被错误置空的问题，解决已复现的树冠随距离出现、消失现象。性能工作包括虚拟机时钟、可选向量拷贝、不可变描述符缓存、资源释放队列分片、原子任务领取、并行完成通知和内存同步扫描优化。插帧输出与原生帧率分别记录，不能将标题栏 FPS 乘二当成实测。当前先以步行场景的实际输出 60 fps 为目标，尚未达标；之前的持续驾驶 30 fps 也未完成验收。

仓库只含源码、可移植配置和测量工具。游戏文件、存档、缓存、截图、第三方 SDK DLL 和个人远程配置均在仓库外。

关闭游戏虚拟机内的 Hyper-V/VBS、保留当前稳定性配置后，已安装版本的步行短测平均输出 **55.30 fps**，原生 **27.70 fps**，最低连续 5 秒输出 **49.2 fps**。仍未达到 60 fps；这次短测不能归因于其中某一项改动，也不代表所有场景的固定提升。

## 构建和启动

需要 Windows x64、Rust（见 rust-toolchain.toml）、Visual Studio C++ Build Tools 和 Windows SDK。

```powershell
cargo build --release --locked -p victory
cargo xtask policy
.\scripts\play-w7800.ps1 -GameExe 'D:\MyGame\game_scarlett_master.exe' -Config 'D:\VIctoryData\victory.toml' -FidelityFxDir 'D:\FidelityFX\bin'
```

从 AMD 官方 [FidelityFX SDK](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK) 获取签名的 loader、framegeneration 和 upscaler DX12 DLL。SDK 必须在 W7800 上提供名称精确为 `3.1.6` 的 upscaler；指定版本不存在时会报错。`dlaa` 是沿用上游的原生尺寸模式名称，这个配置实际使用 AMD FSR。

把 [victory.example.toml](victory.example.toml) 复制到仓库外，设置自己的 game_dir、cache_dir、data_dir。独立测试应使用单独的 data_dir，先备份存档。首次访问场景或更新驱动后仍可能编译管线并卡顿。

启动脚本使用 [固定画质配置](profiles/w7800-native1080.json)，退出后恢复环境变量。32 vCPU 的测试 VM 可加 `-AffinityMask 4294967295`，默认不假定其他机器有相同 CPU 数量。

W7800 配置现在保持 `VICTORY_PORT_CONSTANTS=0`，这是场景切换 GPU 卡死后的稳定性措施；原生画质及动态描述符修复保留。历史共享常量内存的帧率不能直接视为当前配置的结果。刷新任务采用自适应分组，完成通知减少锁操作，关闭统计时跳过纯统计原子写入。`VICTORY_GUARD_BESIDE` 保持关闭。

## 验证和回退

- [Windows xmem 实验移植](docs/windows-xmem.md)：新版转换器已支持进入步行场景；共享内存、常量直连和同步批处理仍为默认关闭的实验，尚未带来帧率提升。
- [优化和测量结果](docs/w7800-validation.md)
- [源码来源与移植归因](docs/w7800-provenance.md)
- [KVM 时钟与 NUMA](docs/w7800-kvm.md)
- [资源政策](docs/asset-policy.md)、[第三方声明](THIRD_PARTY_NOTICES.md)、[GPLv3](LICENSE)

回退时关闭本版本，恢复备份的程序和启动配置，保留存档。只回退拷贝/缓存优化时，可在自己的配置副本中把 VICTORY_SAFE_COPY_VECTOR、VICTORY_SHAPE_CACHE 改为 0；VICTORY_GPU_TIMINGS=1 恢复统计。不要回退已确认的动态描述符修复来换取帧率。

`VICTORY_PORT_CONSTANTS=0` 使用复制内存路径。共享内存路径曾减少 CPU 搬运，但现已撤下；场景切换卡死的具体根因尚未证明。短测不能证明长时间游玩的稳定性，性能记录仍明确区分输出与原生帧率。

[上游原始说明](docs/upstream-foxhound.md)中的 NVIDIA 下载和性能描述属于上游版本，不是本分支的测试结果。
