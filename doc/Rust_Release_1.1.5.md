# AudioLib Explorer 1.1.5 发布记录

GitHub 于 2026-11-29 08:31:27 UTC（北京时间 16:31:27）将 `v1.1.5` 发布为 Latest。七份归档和七份 SHA256 文件通过线上核验。 [正式发布](https://github.com/Freedragonlancer/AudioLib-Explorer/releases/tag/v1.1.5)

## 发布范围

本版改进目录身份校验、schema 8 扫描兼容、桌面结果刷新和后台工作收尾，并限制服务器预览、IPC 与远端快照解压的资源占用。API v1、本地写 schema 8、服务端迁移 schema 9 及快照读取 `3..=9` 沿用 1.1.4。开发中的桌面外观与布局改版留在开发工作区。 [库和桌面结果刷新](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/407) [复审与兼容修复](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/409)

## Beta 验收和正式源码

- Windows x64 MSVC/ASIO 的相关源码和兼容回归沿用 `799087b` 的通过证据。隔离 Beta 包在 `973211f` 构建、portable 验收及并排安装通过。构建耗时 1,270.1 秒，外部依赖全部复用。 [复审验证](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/409) [版本准备](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/410)
- macOS 原生库管理通过 30 项。APFS 拒绝创建非法 UTF-8 文件名时，修正后的夹具仍检查查找和重新链接拒绝该路径，并保留原记录。目录身份回归通过 7 项，Debug 清理仅作用于独立 target。冻结的 Mac Beta 服务端在 `5eba403` 通过健康检查和配置根实读。Windows 远端冒烟通过 10/10，配置根内音频读取 20/20，隔离同步 909,342 条、10,150.7 MiB，耗时 147.8 秒。处于配置根外的 828,780 条记录与上一版一致。 [APFS 夹具修复](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/411)
- Linux ARM64 原生 headless 服务端通过严格 Clippy，迁移 5 项和 AI 转发 9 项。该证据保留 `973211f` 的原提交身份。Linux 发布容器与 Docker 包边界的 6 项及 58 项隔离模拟均通过。 [容器生命周期](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/408)

冻结 Beta `5eba403eb3a50ad3b5a9d46e692837eed524e3ed` 和正式 main `0e5f0c9e8016a1f985988d46ca20ac0a4714d212` 共享源码树。七份正式归档绑定标签 `v1.1.5`，注释标签对象为 `18d7a345e4f140c40b321feb1efe5df3a38614c2`。 [正式晋升](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/412)

## 平台验收与缓存

| 平台 | 构建（秒） | 打包（秒） | 验收（秒） |
| --- | ---: | ---: | ---: |
| Windows x64 客户端 | 2.1 | 28.6 | 20.4 |
| Windows x64 服务端 | 114.9 | 15.1 | 9.9 |
| macOS arm64 客户端 | 1,018.8 | 93.8（含验收） | 10 项通过 |
| macOS arm64 服务端 | 100.2 | 29.8 | 17.1 |
| Linux x64 服务端（仿真） | 550.9 | 13.8 | 11.4 |
| Linux arm64 服务端（Docker 输入） | 196.5 | 30.0 | 10.3 |

Windows 正式客户端构建复用 Beta 的两个 EXE，SHA256 一致。Windows 服务端验收的合成资料库生成器单独构建，耗时 63.8 秒。Windows 的 8 GiB 清理保留 6.95 GiB。Linux AMD64 使用已登记的持久 target，8 GiB 清理保留 1,813,823,748 逻辑字节。Cargo 日志中记录了 255 项编译，未启用 Fresh 明细。Linux ARM64 在修正容器 HOME 后复用已通过的构建进入打包。原生服务端各通过 9 项验收。

Mac 客户端在固定 checkout 和 Release target 上预编译耗时 936.8 秒，正式构建耗时 1,018.8 秒。Cargo 编译记录从 418 条降至 20 条，包含桌面程序在内的 6 个工作区包重新编译，正式构建耗时多 82.0 秒。两次未签名二进制 SHA256 一致。正式阶段先运行服务端计划，1.1.4 则先运行客户端计划，重编触发原因尚未证实。正式客户端使用 ad-hoc 签名并通过原生启动验收。8 GiB 维护时总量已在预算内，为 6,358,791,681 字节（5.92 GiB）。两处 `release/deps` 均保留，清理回收 0 字节。

| Docker 归档 | 体积（字节） | 构建与导出（秒） | 运行验收（秒） |
| --- | ---: | ---: | ---: |
| linux/amd64 | 240,266,405 | 87.18 | 12.15（8/8） |
| linux/arm64 | 221,033,636 | 61.58 | 约 14.13（8/8） |

Linux AMD64 构建和 Docker 验收使用 Apple Silicon 主机上的 x86_64 仿真。Linux ARM64 使用原生容器。两路都通过自有验证卷的归档启动、健康与停止检查，验证容器和卷已清理。

## 同一草稿的上传

七份已验收的文件对分批进入一个协调器，Docker 和原生包共用两个槽位。Docker ARM64 与 Linux 原生包先并行，原生包核验完成后 Docker AMD64 启动，两份 Docker 上传随后重叠。14 次 POST 均成功，未触发单路补传。首个 Docker 上传任务启动至两份 Docker 资产核验完成约 865.6 秒。 [上传协调器](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/406)

| 架构 | 本地读取与 SHA256（秒） | 归档 POST（秒） | 校验文件 POST（秒） | 远端核验（秒） |
| --- | ---: | ---: | ---: | ---: |
| ARM64 | 1.495 | 606.156 | 1.028 | 7.214 |
| AMD64 | 1.570 | 742.378 | 1.037 | 7.290 |

归档 POST 含文件流读取、网络传输及 GitHub 响应。两笔 POST 的时间重叠。

## 正式资产与固定安装

同一 Release 从草稿转为 Latest 后，核对了十四项资产的精确名称、`uploaded` 状态、大小与 SHA256。下载的七份校验文件与已验收副本逐字节匹配。 [正式资产](https://github.com/Freedragonlancer/AudioLib-Explorer/releases/tag/v1.1.5)

Windows 固定 `local_release/` 使用已验收的 portable 包。发布后的归档 SHA256 与本机接受的原始 ZIP 一致。安装复核通过 908 项包内文件、两个 EXE 的 SHA256、`AudioLibCli 1.1.5` 和一次隔离启动。发布后复核时 908 项文件均已匹配，复制 0 项。正常资料库与设置继续使用独立数据目录。

| 归档 | SHA256 |
| --- | --- |
| `AudioLibExplorer-v1.1.5-macos-arm64.zip` | `58a4ef4e1d484836c2ea3c4a565be480956276f0e3bcb22857a55b3f5e07a371` |
| `AudioLibExplorer-v1.1.5-win-x64-portable.zip` | `a3414f1b00069c9d36476e8022817a4446539bc1462e4d2e3061b56e198dca1b` |
| `AudioLibServer-v1.1.5-docker-linux-amd64.tar.gz` | `2e06f2a587c4fc8b3629549fa0b78a53d84062f746e181d41e6994bd4007f7cc` |
| `AudioLibServer-v1.1.5-docker-linux-arm64.tar.gz` | `c03fe5501856cdad1ddd6876ada4b29a177e78537b8929badaffa99eefc0d543` |
| `AudioLibServer-v1.1.5-linux-x64.tar.gz` | `ff0f1bb6f5d660c50575e4e573ae8b6f8563f971716d1ebff16dfefe38277226` |
| `AudioLibServer-v1.1.5-macos-arm64.tar.gz` | `9629d725b457c36c8f9b96814365a3772e095a23d45946e41d01494b7835c88d` |
| `AudioLibServer-v1.1.5-win-x64.zip` | `d24333496f54dcfeae39259be1c433b42b522372c477314428a212f0b965b75d` |
