# AudioLib Explorer 1.1.7 发布记录

GitHub 于 2026-12-01 02:33:21 UTC（北京时间 10:33:21）将 `v1.1.7` 发布为 Latest。七份归档和七份 SHA256 文件通过线上核验。 [正式发布](https://github.com/Freedragonlancer/AudioLib-Explorer/releases/tag/v1.1.7)

## 发布范围

1.1.7 相对 [1.1.6](Rust_Release_1.1.6.md) 为 PATCH，优化复合关键词的 BM25 首页、全部字段的精确目录统计，以及已完成搜索的目录切换。全部字段按相关性排序时，先显示可用首页，再更新目录计数、精确总数和分页。API `/api/v1/`、本地写 schema 8、专用服务端写 schema 9、快照读取 `3..=9` 和完整资料库格式沿用 1.1.6。 [发布说明](Rust_Release_Notes.md#117-关键词搜索提速与目录切换)

桌面菜单按音效库、编辑、检索、试听、视图、设置和帮助组织。检索菜单集中管理字段范围、可见性与排序，音效库菜单管理数据源与扫描，编辑菜单收纳库内记录移出。主窗口显示服务器资料库刷新进度，目录侧栏为选中行与滚动条留出间距，原 Default 2 成为默认主题，原主题可在外观设置中选择 Old。 [刷新进度](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/423) [目录侧栏](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/424) [菜单结构](Rust_Architecture.md)

## 搜索性能实测

同一份含 1,115,391 条记录的 r899 只读快照在 Windows x64 Release 上复测，按相关性排序，每页 200 行，保留操作系统文件缓存。首页计时包含取得结果行，打开快照、后续目录计数、界面绘制和 Waveform 各自独立。下面三组数据各有比较基线。

| 场景 | 比较范围与样本 | 结果 |
| --- | --- | --- |
| `metal impact` 首次搜索首页 | 复测以 `4bea2cb` 为基线。每版每个字段范围 30 次，每次新建 DataProvider，无排名缓存命中 | 主字段 P95 从 662.99 降至 383.39 ms，全部字段从 681.51 降至 372.14 ms |
| `metal impact` 全部字段精确目录统计 | 分级发布与多词目录统计改动以 `5439c9e` 为基线。两版各测 12 词 × 5 轮，所列是该词的中位数 | 首页从 724.3 降至 633.5 ms，目录统计从 12,391.5 降至 457.8 ms，两阶段顺序调用从 13,110.0 降至 1,093.2 ms |
| 完成 `impact` 搜索及目录统计后首次进入目录 | 目录范围复用改动前，同机指定目录单次为 508.02 ms。新版使用 50 个新进程，每轮首次进入四个目录 | 指定目录有 727 条命中，50 次 P95 为 2.52 ms。四个目录合计 200 次，P95 为 5.57 ms，最大 10.34 ms |

最终 BM25 复测还核对了 12 个词在主字段和全部字段的 498,844 条有序结果、精确总数和目录计数。`metal impact` 的 26,380 个主字段分数与 SQLite 原生 BM25 逐位一致。最终版该词的全部字段目录统计单独计时，P50 为 468.01 ms，P95 为 504.59 ms。上述性能数据限于所列快照、查询和数据层阶段。原生 Windows 显示帧计时未获得有效样本。 [目录复用](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/425) [分级首页与目录统计](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/426) [BM25 复测](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/427) [完整条件与逐词数据](reviews/Keyword_Search_First_Page_2026-12-01.md)

## Beta 验收

首轮候选 `d241e96ac45656b9ccea7ad14b3fb61ddb6c0a76` 由版本准备 PR 合入。菜单重组 `8eaf33a` 进入 Beta 后暂停晋升并复审，修正重复选择修改时间排序可能使菜单标记与列表顺序脱节的问题。排序标记由当前排序推导，定向测试覆盖两种方向的重复选择、切换以及恢复默认。最后冻结的 Beta `06893f1b3ecb383b5891d32c975380ad0933f3f3` 与复审 PR 源提交 `ba285704b97d0269a473d026a22d28d6e72c0c9b` 的 Git 源码树相同，均为 `ebf67f5709b29450b68697802394eb49c20c4cd1`。 [版本准备](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/428) [菜单复审修正](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/429)

- Windows x64 MSVC/ASIO 的格式、受影响包严格 Clippy、41 项桌面及 2 项核心定向测试通过。隔离 Beta 客户端通过 portable 验收 8/8，构建、打包、验收及并排安装分别耗时 1,438.5、24.9、20.0 和 10.8 秒，Cargo 记录 229 条 `Compiling`。实际 Windows 原生窗口验证了七组菜单和「添加数据源」的三个入口，确认对话框可用 Esc 关闭。新配置使用 Default，已有 Old 配置保留，界面中确认可切换为 Old。
- Windows Beta 远端冒烟通过 10/10，配置根内音频读取 20/20。隔离同步 909,342 条记录、10,150.7 MiB，耗时 152.6 秒。828,780 条记录位于配置根外，与 1.1.6 相同。
- Linux ARM64 原生检查通过服务端许可证预检、格式、数据库全目标严格 Clippy，以及 82 项数据库定向测试和 1 项服务端 HTTP 搜索测试。另行运行的真实快照评分对照采用 Windows 证据。Linux 证据源仍为 `d241e96a`，其 Cargo 清单和锁文件、工具链、Cargo 配置、数据库及其他依赖包、服务端与验证工具和冻结 Beta 对应输入一致。Linux AMD64 使用上一版 schema 2 收据完成固定镜像、工具链、编译器和 wrapper、Cargo registry 路径及 remap 输入预检。
- macOS ARM64 的冻结 Beta 服务端原生包通过 9 项验收。专用 Beta 实例健康检查和一个配置根的 4 KiB 实际读取通过，服务端提交与冻结候选相符。构建、打包及验收分别耗时 60.9、14.3 和 9.4 秒。专用 Beta 更新耗时 253 秒，原资料库身份和 revision 核对一致。

## 正式源码与平台验收

正式 main/tag 提交为 `24263017278f7231f7c738bedca4883ffc2d9e78`，注释标签对象为 `d3fb348cabb5f1be8a9d0f5ff42c7e1fd128c7d1`。正式源码树与冻结 Beta 相同，各正式归档绑定 `v1.1.7`。 [正式晋升](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/430)

| 平台 | 构建（秒） | 打包（秒） | 验收（秒） | 通过 |
| --- | ---: | ---: | ---: | ---: |
| Windows x64 客户端 | 1.9 | 27.1 | 19.9 | 8/8 |
| Windows x64 服务端 | 126.7 | 15.2 | 9.8 | 9/9 |
| macOS arm64 客户端 | 3.8 | 92.6（含原生验收） | 同打包阶段 | 10/10 |
| macOS arm64 服务端 | 131.8 | 27.7 | 16.8 | 9/9 |
| Linux AMD64 服务端（仿真） | 213.2 | 12.1 | 10.7 | 9/9 |
| Linux ARM64 服务端（Docker 输入） | 187.8 | 15.1 | 6.6 | 9/9 |

Windows 正式客户端两个 EXE 的 SHA256 与 Beta 逐一匹配。服务端 Cargo 记录 107 条 `Compiling`，验收用的合成资料库生成器单独构建，耗时 77.7 秒。运行验收结束时终止自有测试进程，Windows Ctrl+C 正常停机和写入排空沿用 1.1.6 专项验证证据。两份正式包验收后，8 GiB 缓存维护耗时 4.6 秒，保留 8,042,679,297 逻辑字节（约 7.49 GiB），回收 0 字节，主机和目标的 Release build 与 deps 均保留。

Mac Beta 在固定 checkout 上预编译客户端耗时 987.6 秒，Cargo 记录 24 条 `Compiling`。正式标签沿用同一 Release target、Rust 1.97.1 和 SDK 27.0，先验收客户端，再构建和验收服务端。正式客户端构建阶段耗时 3.8 秒，其中 Cargo 耗时 0.66 秒，无 `Compiling`，两份未签名二进制与 Beta SHA256 逐一匹配。正式服务端记录 19 条 `Compiling`。两份包均通过后做了一次 8 GiB 缓存维护，耗时 4.7 秒。原有 7,297,057,096 逻辑字节（约 6.80 GiB）低于预算，回收 0 字节，主机和 arm64 目标的 `release/deps` 均保留。 [原生发布顺序与缓存](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/418)

Linux AMD64 在 Apple Silicon 主机仿真中构建。固定镜像、工具链、Cargo 实际使用的编译器与 wrapper、registry 路径和 remap 参数通过输入核对，最终保存 schema 2 收据。Cargo 记录 248 条 `Fresh` 和 7 条 `Compiling`，与 1.1.6 的计数一致，构建耗时少 29.7 秒。8 GiB 缓存维护耗时 2.6 秒，保留 2,107,699,626 逻辑字节（约 1.96 GiB），回收 0 字节。Linux ARM64 使用原生容器，其缓存维护耗时 1.5 秒。

| Docker 归档 | 体积（字节） | 构建与导出（秒） | 运行验收（秒） | 通过 |
| --- | ---: | ---: | ---: | ---: |
| linux/amd64 | 240,433,106 | 81.52 | 11.72 | 8/8 |
| linux/arm64 | 221,177,558 | 46.98 | 10.30 | 8/8 |

两份 Docker 归档分别使用同架构已验收的 Linux 原生包，均通过隔离启动、健康和停止检查。

## 同一草稿的上传

七份已验收的文件对分批进入同一草稿，Docker 与原生包共用两个上传槽位。14 次 POST 均成功。首个 Docker 任务启动至两份 Docker 文件对核验结束耗时 817.877 秒，比 1.1.6 少 311.278 秒。首个原生任务启动至最后一对文件核验结束耗时 1,134.059 秒，包含等待后续包就绪的时间，比 1.1.6 少 336.546 秒。 [上版上传记录](Rust_Release_1.1.6.md#同一草稿的上传)

| 架构 | 上传主机入盘与复验（秒） | 协调器读取与 SHA256（秒） | 归档 POST（秒） | 校验文件 POST（秒） | 远端核验（秒） |
| --- | ---: | ---: | ---: | ---: | ---: |
| ARM64 | 0.739 | 1.412 | 748.949 | 1.010 | 7.232 |
| AMD64 | 0.916 | 1.513 | 691.757 | 1.060 | 7.368 |

归档 POST 计时包含文件流读取、网络传输和 GitHub 响应。两份归档 POST 各有重叠，整批耗时使用任务时钟的起止点。

## 正式资产与固定安装

版本契约预检通过。原草稿转为 Latest 后，线上核对十四项资产的精确名称、大小、`uploaded` 状态和 SHA256，并下载七份校验文件与已验收副本逐字节核对。 [正式资产](https://github.com/Freedragonlancer/AudioLib-Explorer/releases/tag/v1.1.7)

Windows 固定 `local_release/` 在发布前使用已验收的 portable 包更新，安装阶段耗时 92.5 秒，核验 908 项文件并复制 22 项。发布后复核于 02:34:14 UTC（北京时间 10:34:14）通过。正式 ZIP 的 SHA256 与线上一致，ZIP 内 906 个文件逐个匹配。固定安装的 908 个包内文件均已匹配，包含本机两份 EXE 的 SHA256 文件，复制 0 项。两个 EXE 的 SHA256 与线上归档和 Beta 一致，`AudioLibCli 1.1.7` 和一次隔离启动通过。正常资料库与设置继续使用独立数据目录。

| 归档 | SHA256 |
| --- | --- |
| `AudioLibExplorer-v1.1.7-macos-arm64.zip` | `feb568f568f67356ee2bf04f1010f0a20880d4608c7becac6eacb3887cf19004` |
| `AudioLibExplorer-v1.1.7-win-x64-portable.zip` | `32d65398539d3c53a789d8a10f93979c3604d4dd5ab83a5fe91a3c4de614f5f1` |
| `AudioLibServer-v1.1.7-docker-linux-amd64.tar.gz` | `b8a2a7ca7fa9de75410b20fd634f8a798b1961c3a6a4e4060ee28020f7c6f404` |
| `AudioLibServer-v1.1.7-docker-linux-arm64.tar.gz` | `50abd94a77fc4c94d4dc257a2d31f465a6571d4a0b9e666be71df78afa78bd97` |
| `AudioLibServer-v1.1.7-linux-x64.tar.gz` | `17aba39278fdb233fae4ab5a6c2b643d71db1216e9fd33faf8f02d0a2ca485ac` |
| `AudioLibServer-v1.1.7-macos-arm64.tar.gz` | `9dd73845befe475f5b96047441b47df41f68e4445368c61a562350a7da8dea34` |
| `AudioLibServer-v1.1.7-win-x64.zip` | `556c5d1f192dd09392792b5bfc0f249fd20c09c50361f6a013889cfe54b20014` |
