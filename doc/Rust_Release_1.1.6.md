# AudioLib Explorer 1.1.6 发布记录

GitHub 于 2026-11-30 02:12:27 UTC（北京时间 10:12:27）将 `v1.1.6` 发布为 Latest。七份归档和七份 SHA256 文件通过线上核验。 [正式发布](https://github.com/Freedragonlancer/AudioLib-Explorer/releases/tag/v1.1.6)

## 发布范围

新增石墨色与琥珀色的 Default 2 主题，改善资料库侧栏选中项和滚动条的间距，并补充关于页面的产品介绍和开发者署名。服务端限制繁忙的状态与能力查询，改进 Windows 证书读取受阻时的正常停机，并提供 `--debug` 运行摘要。API v1、本地写 schema 8、服务端迁移 schema 9 和快照读取 `3..=9` 沿用 1.1.5。 [关于页面](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/415) [侧栏](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/416) [服务端修复与诊断](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/417) [发布说明](Rust_Release_Notes.md#116-外观选项与服务端稳定性)

## Beta 验收和正式源码

- Windows x64 MSVC/ASIO 严格 Clippy 通过。桌面外观 4 项、侧栏 10 项和核心设置 1 项定向测试通过，并在隔离界面中检查了 Default 和 Default 2。并排 Beta portable 包通过 8 项本机验收，客户端构建耗时 1,590.6 秒，Cargo 记录 386 条 `Compiling`。
- macOS Beta 服务端通过 9 项原生包验收。首次验收的解包权限受进程 `umask` 影响，恢复标准 `022` 后复用同一归档通过。专用 Beta 实例随后通过健康检查和一个配置根的实读，更新和备份共耗时 274 秒。
- Windows Beta 远端冒烟通过 10/10，配置根内音频读取 20/20。隔离同步 909,342 条记录、10,150.7 MiB，耗时 147.1 秒。828,780 条记录位于配置根外，与 1.1.5 相同。
- Linux ARM64 原生 headless 配置通过格式、严格 Clippy 以及状态查询锁竞争、TLS 证书续载、诊断日志和 `--debug` 命令行定向回归。

冻结 Beta `3cb277437a8360a4366d1d8a972ffd8f751f503d` 与正式 main `464e3e27b8514cc48e6a63be5006e9b35a1bacb4` 的 Git 源码树相同。七份正式归档绑定标签 `v1.1.6`，注释标签对象为 `78cac7bfd911e5c87133cd59def03efe08d3c4e7`。 [版本准备](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/419) [正式晋升](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/420)

## 平台验收与缓存

| 平台 | 构建（秒） | 打包（秒） | 验收（秒） | 通过 |
| --- | ---: | ---: | ---: | ---: |
| Windows x64 客户端 | 1.9 | 25.4 | 19.2 | 8/8 |
| Windows x64 服务端 | 124.7 | 14.0 | 9.4 | 9/9 |
| macOS arm64 客户端 | 4.4 | 170.9（含原生验收） | 同打包阶段 | 10/10 |
| macOS arm64 服务端 | 106.4 | 16.1 | 10.6 | 9/9 |
| Linux AMD64 服务端（仿真） | 242.9 | 16.0 | 15.1 | 9/9 |
| Linux ARM64 服务端（Docker 输入） | 194.6 | 24.6 | 7.7 | 9/9 |

Windows 正式客户端的 Cargo 构建无 `Compiling`，两个 EXE 的 SHA256 与 Beta 一致。服务端合成资料库生成器单独构建，耗时 72.7 秒。两个正式包验收后，8 GiB 缓存维护保留 7,259,638,340 逻辑字节（约 6.76 GiB），主机和目标的 Release 依赖均保留。

Mac Beta 客户端在固定 checkout 和 Release target 上预编译耗时 1,061.0 秒，Cargo 记录 24 条 `Compiling`。正式标签沿用同一 target、Rust 1.97.1 和 SDK 27.0，先完成客户端构建、ad-hoc 签名打包及原生验收，再进入服务端阶段。正式客户端构建耗时 4.4 秒，指纹日志无 `Compiling`，两份未签名二进制的 SHA256 与 Beta 逐一相同。相比 1.1.5，正式客户端构建阶段缩短 1,014.4 秒。两版各自的预编译与正式构建合计耗时分别为 1,955.6 秒和 1,065.4 秒，少用 890.2 秒。计时为构建阶段，不含打包与验收。最后一次 8 GiB 维护耗时 3.1 秒，保留 6,829,718,596 逻辑字节（约 6.36 GiB），预算内回收 0 字节，保留 Release 依赖。 [原生发布缓存与顺序](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/418)

Linux AMD64 通过固定镜像、Cargo registry 路径和 remap 参数的预检，并在发布 checkout 核对 Cargo 实际使用的 `rustc` 与 wrapper。原生包验收生成 schema 2 构建输入收据。构建日志记录 248 条 `Fresh`、7 条 `Compiling`，耗时较 1.1.5 的 550.9 秒减少 308.0 秒（约 55.9%）。8 GiB 缓存维护保留 1,960,595,141 逻辑字节（约 1.83 GiB）。AMD64 使用 Apple Silicon 主机的 x86_64 仿真，ARM64 使用原生容器。

| Docker 归档 | 体积（字节） | 构建与导出（秒） | 运行验收（秒） | 通过 |
| --- | ---: | ---: | ---: | ---: |
| linux/amd64 | 240,392,503 | 82.89 | 11.60 | 8/8 |
| linux/arm64 | 221,125,410 | 51.34 | 10.42 | 8/8 |

两份 Docker 归档分别使用同架构已验收的 Linux 原生包，均通过隔离启动、健康和停止检查。

## 同一草稿的上传

七份已验收的归档和校验文件分批进入同一草稿。Docker 与原生包共用两个上传槽位。Docker ARM64 首轮任务耗时 665.791 秒，归档 POST 在 657.951 秒后连接中断，校验文件尚未上传。断线后 33.8 秒，AMD64 在途任务完成并通过远端核验。随后回查同一草稿，从 AMD64 完成到两路回查结束耗时 15.5 秒，其中探测执行约 14.9 秒。回查确认 ARM64 缺归档和校验文件，AMD64 文件对齐全，协调器切为单路补传 ARM64。

协调器共发起 15 次 POST，14 次成功。首个 Docker 任务启动至两份 Docker 文件对核验结束耗时 1,129.155 秒，较 1.1.5 的约 865.6 秒多约 263.6 秒。首轮失败的 ARM64 POST 与 AMD64 上传重叠。AMD64 核验完成至 ARM64 补缺核验结束耗时 429.587 秒。首个原生任务启动至最后一对文件核验结束耗时 1,470.605 秒，包含等待后续包就绪的时间。 [上传协调器](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/406)

| 架构 | 上传主机入盘与复验（秒） | 协调器读取与 SHA256（秒） | 首轮失败归档 POST（秒） | 成功归档 POST（秒） | 校验文件 POST（秒） | 远端核验（秒） |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| ARM64 | 0.554 | 2.328 | 657.951 | 365.295 | 1.020 | 11.506 |
| AMD64 | 0.595 | 1.500 | — | 673.689 | 1.199 | 7.366 |

POST 计时包括文件流读取、网络传输和 GitHub 响应。ARM64 远端核验为两次上传尝试的合计，草稿回查另计。

## 正式资产与固定安装

版本契约预检通过。原草稿转为 Latest 后，线上核对十四项资产的精确名称、大小、`uploaded` 状态与 SHA256，并下载七份校验文件与已验收副本逐字节核对。 [正式资产](https://github.com/Freedragonlancer/AudioLib-Explorer/releases/tag/v1.1.6)

Windows 固定 `local_release/` 在发布后于 02:13:21 UTC（北京时间 10:13:21）完成复核。正式 Windows ZIP 的 SHA256 与线上一致，ZIP 内 906 个文件逐个匹配。固定安装的 908 个包内文件均已匹配，包含本机两份 EXE 的 SHA256 文件，复制 0 项。两个 EXE 的 SHA256 与 Beta 和正式 portable 包一致，`AudioLibCli 1.1.6` 和一次隔离启动通过。正常资料库与设置继续使用独立数据目录。

| 归档 | SHA256 |
| --- | --- |
| `AudioLibExplorer-v1.1.6-macos-arm64.zip` | `27bf9bdde9fcc32efe733c8d1e7ccd79e5325a0ef3b180b94aa2068e5268fa26` |
| `AudioLibExplorer-v1.1.6-win-x64-portable.zip` | `1941ac78a7db57e705782676d3104130bdb2ac09126507dabe515f4896f4c46a` |
| `AudioLibServer-v1.1.6-docker-linux-amd64.tar.gz` | `34518a75f6b96e6b3a23727b4b439a425cb0d6ce2fd0fbb39cc9cb169b8fc41d` |
| `AudioLibServer-v1.1.6-docker-linux-arm64.tar.gz` | `ce945127e3c158cca5636ce0698026379b98ba6479b974b2d9d2180255f85440` |
| `AudioLibServer-v1.1.6-linux-x64.tar.gz` | `6fed2dc5c1b91c135aa39728654ee63f42a1db77748d409aca84ca45b17e731b` |
| `AudioLibServer-v1.1.6-macos-arm64.tar.gz` | `76214b6362b9eab80837d14c7fd5c30cb9e0f4b61353cb52915c37a22bd60ec3` |
| `AudioLibServer-v1.1.6-win-x64.zip` | `c3076d08a00a0441df821e38db7c403d3d2f0d17c82c87bf575e300f5ae3e0fe` |
