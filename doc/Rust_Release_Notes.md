# 1.1.7 关键词搜索提速与目录切换

程序 1.1.7 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

## 搜索性能

- **复杂关键词更快返回首页。** BM25 将大批候选分给多个读取线程评分，并让文档长度读取与短语统计重叠。在同一份 1,115,391 条记录的快照上，`metal impact` 首次查询的首页 P95，主字段从 663 ms 降至 383 ms，全部字段从 682 ms 降至 372 ms。
- **多词查询更快算齐目录计数。** 复用主字段的已排序结果，只在关键词命中的目录中找补充结果。对同一快照的 `metal impact` 全部字段查询，精确目录统计中位数从 12.39 秒降至 0.46 秒。
- **全部字段按相关性排序时，搜索结果可先显示。** 主字段命中足以填满首页时先显示这批结果，后台继续补齐路径命中、目录计数和精确总数。主字段不足一页时，当前请求按相关性顺序补齐首页。
- **搜索完成后，首次进入命中目录可复用已有结果。** 全库搜索 `impact` 并完成目录统计后，首次进入四个命中目录的结果页查询 P95 为 5.72 ms。

以上为 Windows x64 Release 在同一只读快照上的数据层实测，系统文件缓存保留，界面绘制另计。各项对照基线、样本量和结果顺序核对见 [搜索性能复测](https://github.com/Freedragonlancer/AudioLib-Explorer/blob/a992c4619b35cdbd2809512f6c7e6325e10885ea/doc/reviews/Keyword_Search_First_Page_2026-12-01.md)。

## 界面

- **菜单栏**按音效库、编辑、检索、试听、视图、设置和帮助组织。数据源和扫描在「音效库」，字段范围、筛选与排序在「检索」，主题和语言在「设置」。修改时间排序会标记当前方向，在重复选择、切换方向和恢复默认排序后与结果列表同步。

- **搜索范围菜单**用实心圆标记当前范围，可在主字段、全部、仅文件名、仅路径之间切换。
- **资料库目录侧栏**在选中行和滚动条之间留出间距，方便浏览长列表。
- **服务器资料库刷新**在主窗口显示等待、下载和解压进度，失败后可重试。
- **外观**将原 Default 2 设为默认主题，原主题以 Old 保留在外观设置中。

已于 2026-12-01 02:33:21 UTC（北京时间 10:33:21）正式发布。线上 14 项资产与 Windows 固定安装通过核验。 [1.1.7 发布记录](Rust_Release_1.1.7.md)

# 1.1.6 外观选项与服务端稳定性

程序 1.1.6 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

- **Default 2 主题**。新增石墨色层次和琥珀色强调的经典主题，可在外观设置中选择。
- **资料库侧栏**。选中状态与滚动条留出间距，滚动长列表时能清楚看到当前项。
- **服务端响应与停机**。限制繁忙的状态查询等待时间，改进 Windows 上 TLS 证书读取受阻时的正常停机。启动时可选 `--debug` 记录运行摘要，帮助定位间歇性问题。
- **关于页面**。补充产品介绍和开发者署名。

已于 2026-11-30 02:12:27 UTC（北京时间 10:12:27）正式发布。线上 14 项资产与 Windows 固定安装通过核验。 [1.1.6 发布记录](Rust_Release_1.1.6.md)

# 1.1.5 资料库兼容与运行稳定性

程序 1.1.5 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

- **资料库和扫描**。改进目录身份校验和目录索引维护，保留旧版 CLI 对 schema 8 资料库的扫描兼容。目录操作使用稳定 ID，避免因路径大小写或别名选错目录。
- **桌面端**。搜索和扫描后的结果按需更新，保留仍然有效的选中素材。关闭窗口时等待已提交的写入和后台任务收尾。
- **服务器和播放**。限制并发预览、IPC 请求和快照解压的资源占用，改进 Waveform 缓存更新及服务器迁移与关闭时的协调。
- **更新与发布**。验证正式包可继续用于应用内更新。Mac 发布缓存与 Debug 检查分开，原生包和 Docker 包共用同一草稿的双路上传额度。

已于 2026-11-29 08:31:27 UTC（北京时间 16:31:27）正式发布。线上 14 项资产与 Windows 固定安装通过核验。 [1.1.5 发布记录](Rust_Release_1.1.5.md)

# 1.1.4 本地数据库位置与音频路径重新匹配

程序 1.1.4 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

- **数据库导出**。在「音效库管理 → 本地设置」导出可单独打开的 SQLite 数据库。新建本地库时可分别选择音频文件夹和数据库保存位置。
- **新建库失败后重试**。SQLite 初始化成功后才写入选定的目标文件名。初始化失败或取消后，可在原路径重试。
- **更改数据库位置**。校验副本后切换到新位置，保留原库文件。播放历史、搜索工作区和厂商导入暂存数据随本机库登记接续。
- **重新匹配音频路径**。按相对路径、文件名及音频属性为缺失文件查找候选。预览中可逐页选择，确认后先备份再更新路径，保留素材 ID、Metadata 和标注。也可选择迁移整个目录。

已于 2026-11-27 16:53:45 UTC（北京时间 2026-11-28 00:53:45）正式发布。线上 14 项资产与 Windows 固定安装通过核验。 [1.1.4 发布记录](Rust_Release_1.1.4.md)

# 1.1.3 加快远端 Waveform 短选区导出

程序 1.1.3 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

- **服务器模式首次拖出**。首次从常见 PCM WAV 拖出短选区时，客户端按范围读取文件头和选区音频。完整缓存和需要解码的格式继续沿用原导出路径。
- **导出反馈**。选区等待期间，状态栏提示首次准备可能需要几秒。
- **本地测试**。限速 1 MiB/s、每次请求额外等待 75 ms 的回环测试中，8 MB WAV 的 2 秒选区从 7.790 秒降至 0.583 秒，两份输出逐字节一致。计时截至 WAV 写入磁盘。

已于 2026-11-23 10:11:47 UTC（北京时间 2026-11-23 18:11:47）正式发布。线上 14 项资产与 Windows 固定安装通过核验。 [1.1.3 发布记录](Rust_Release_1.1.3.md)

# 1.1.2 Windows 波形选区拖出

程序 1.1.2 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

- **服务器模式切片**。框选后立即在后台准备 WAV，首次拖出就绪的文件直接使用准备结果。首次下载原素材时，操作栏显示进度。
- **拖拽反馈**。按住拖出时，等待手形会跟随鼠标移出波形。出现系统复制标记即可松开，投放成功后显示“已导出”。
- **Windows 文件导入**。资源管理器和 REAPER 通过标准文件拖放接收 WAV。REAPER 7.82 已验证按工程设置复制到媒体目录并生成波形峰值。

已于 2026-11-23 04:49:09 UTC（北京时间 2026-11-23 12:49:09） 正式发布。公网十四项资产与 Windows 固定安装已核验。 [1.1.2 发布记录](Rust_Release_1.1.2.md)

# 1.1.1 文件夹导航与服务器管理

程序 1.1.1 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

已于 2026-11-20 18:09:43 UTC（北京时间 2026-11-21 02:09:43）正式发布。七份归档与十四项线上资产核验通过，Windows 固定安装已同步。 [1.1.1 发布记录](Rust_Release_1.1.1.md)

以 `v1.1.0` 为基线。API 版本和资料库可写格式保持兼容。

- **文件夹导航**。路径根据宽度折叠，中间目录可以从省略菜单访问。刷新目录和切换任务时保留完整路径和仍然有效的当前目录。
- **素材详情**。为详细信息的滚动条留出空间，避免遮挡右侧内容。
- **服务器管理**。桌面和网页管理界面按连接、目录与扫描、数据库与后台等职责组织。支持管理的连接可查看、修改或重置旧版快照兼容和试听期间的列表 Waveform 读取调度。新设置即时生效，旧版服务器可继续连接。

# 1.1.0 搜索任务索引与 Waveform 试听

程序 1.1.0 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

已于 2026-11-20 12:25:23 UTC（北京时间 20:25:23）正式发布。七份归档与十四项线上资产核验通过，Windows 固定安装已同步。 [1.1.0 发布记录](Rust_Release_1.1.0.md)

以 `v1.0.9` 为基线提升次版本。搜索任务和 Waveform 的操作有更新，资料库格式沿用 1.0.9。

- **搜索任务索引**。每个搜索任务可选文件夹索引或资料库索引，两种侧栏仍分别显示匹配数。任务页签显示当前范围。旧版同时使用两种索引的任务按资料库索引打开。
- **远端 Waveform**。首屏 Waveform 渐进显示，完整峰值就绪后可直接缩放。拖动试听区与声音列表之间的分隔线，可为 Waveform 增加空间，试听区高度最多拉到默认值的 2.5 倍。
- **试听控件**。双击音高或速度滑杆可单独恢复默认值。音高或速度应用失败时，收起的控件会短暂显示反馈。搜索栏的 AI 切换按钮悬停时保留连续边框。
- **Docker 发布流程**。两种架构验收后可独立上传。上传断线时，协调器等待在途任务退出并回查同一草稿，确认缺项后才切到单路补传。

# 1.0.9 紧凑资料库侧栏与试听控件

程序 1.0.9 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

已于 2026-11-19 22:33:03 UTC（北京时间 2026-11-20 06:33:03）正式发布。七份归档与十四项线上资产核验通过，Windows 固定安装已同步。 [1.0.9 发布记录](Rust_Release_1.0.9.md)

以 `v1.0.8` 为基线使用 PATCH。资料库格式沿用 1.0.8。

- **资料库侧栏**。Classic 和 Studio 将小封面、厂牌名和匹配数排在同一行，保留各字段的显示开关和缺封面时的名称回退。
- **试听控件**。音高和速度共用紧凑外框，点击各自区域可打开滑杆。松开滑杆时应用，数值支持精确输入，按 Enter 提交，按 Esc 取消。音高以整数音分显示。
- **布局细节**。音量读数靠近滑杆，输出状态垂直居中，工作区页签下方增加细分隔线。

# 1.0.8 搜索栏与资料库侧栏

程序 1.0.8 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

已于 2026-11-19 15:21:14 UTC（北京时间 2026-11-19 23:21:14）正式发布。七份归档与十四项线上资产核验通过，Windows 固定安装已同步。 [1.0.8 发布记录](Rust_Release_1.0.8.md)

以 `v1.0.7` 为基线使用 PATCH。资料库格式沿用 1.0.7。

- **搜索栏**。Classic 和 Studio 在关键词与 AI 模式间切换时保持搜索输入框位置和宽度。推荐区域使用搜索框旁的可用空间。
- **资料库侧栏**。文件夹与资料库区段对齐。资料库卡片垂直排列大封面、库名和匹配数，显示项仍可单独切换，缺封面时显示库名。
- **发布流程**。Mac Beta 客户端预编译为正式构建预热 Cargo 缓存。Linux AMD64 保留独立预算缓存。两种 Docker 归档各自记录读取和 SHA256、上传及远端核验耗时。

# 1.0.7 资料库封面与 Waveform 多声道监听

程序 1.0.7 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

已于 2026-11-19 07:33:05 UTC（北京时间 2026-11-19 15:33:05）正式发布。七份归档与十四项线上资产核验通过，Windows 固定安装已同步。 [1.0.7 发布记录](Rust_Release_1.0.7.md)

以 `v1.0.6` 为基线使用 PATCH。资料库格式沿用 1.0.6。

- **资料库封面**。侧栏可选择显示封面、库名和匹配数。仅封面模式会放大封面，缺封面时显示库名。设置可选在启动时补齐本地资料库的封面缓存。
- **Waveform**。Classic 与 Studio 使用细播放位置线和独立刻度。鼠标悬停时显示精确到毫秒的素材时间，缩放后仍按素材时间定位。
- **多声道监听**。素材和设备均支持超过两声道时，监听按钮可切换 MULTI、STEREO 和 MONO。MULTI 将素材声道分别送到输出，远端试听保留所需声道。
- **发布流程**。两种 Docker 镜像验收通过后可各自上传到同一草稿。最终发布前核对完整资产集。

# 1.0.6 青碧经典与 Waveform 操作提示

程序 1.0.6 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

已于 2026-11-19 02:19:43 UTC（北京时间 2026-11-19 10:19:43）正式发布。七份归档与十四项线上资产核验通过，Windows 固定安装已同步。 [1.0.6 发布记录](Rust_Release_1.0.6.md)

以 `v1.0.5` 为基线使用 PATCH。资料库格式沿用 1.0.5。

- **青碧经典**。在视图菜单或外观主题预设中选择 Jade Classic，使用 1.0.3 的经典配色和现行工作台。
- **Waveform**。框选和拖动端点时，操作提示保留在状态区，时长与音频格式可同时读取。Classic 和 Studio 均适用。
- **发布缓存**。Windows 构建按稳定顺序生成路径映射参数，固定工作区可以沿用匹配的 Cargo 指纹。 Unix 服务端的原生发布计划共用 release 编译来构建私有验收夹具工具。

# 1.0.5 短报 RIFF 长度的 WAV 和播放器显示

程序 1.0.5 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

已于 2026-11-18 17:44:08 UTC（北京时间 2026-11-19 01:44:08）正式发布，七份归档与十四项线上资产核验通过，Windows 固定安装已同步。 [1.0.5 发布记录](Rust_Release_1.0.5.md)

以 `v1.0.4` 为基线使用 PATCH。资料库格式沿用 1.0.4。

- **WAV 播放**。普通 RIFF 的长度短报 4 字节时，只要最后的 PCM 数据与帧边界对齐、数据和填充恰好到达文件末尾，播放可读取完整数据。
- **已播放提示**。Classic 和 Studio 用较低饱和度的主题色标识已播放的文件，自定义文字颜色优先。
- **Waveform 选区**。拖出 WAV、选区时长和导出状态共用现有播放器空间。点击选区外或按 Esc 可清除选区。
- **发布流程**。维护者可以将已验收的归档和 SHA256 文件成对上传到同一草稿。原生服务端验收提供独立 JSON 收据，供 Docker 打包校验。

# 1.0.4：Classic 界面、结果列表与 OpenAI 官方供应商

程序 1.0.4 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

已于 2026-11-18 15:03:21 UTC（北京时间 2026-11-18 23:03:21）正式发布 [v1.0.4](https://github.com/Freedragonlancer/AudioLib-Explorer/releases/tag/v1.0.4)。七份归档与十四项线上资产已核验，Windows 固定安装同步通过。源码、各平台验收和覆盖范围见 [1.0.4 发布记录](Rust_Release_1.0.4.md)。以 `v1.0.3` 为基线使用 PATCH。资料库格式沿用 1.0.3，无需新迁移。

- **结果与 Waveform**：在双侧栏的紧凑布局优先保留文件名、时长和 Waveform。结果与目录统计独立反馈，列表预览按可见窗口加载并按文件 ID 更新。
- **Classic 与监听**：Classic 使用石墨色表面、琥珀色搜索与焦点提示、绿色播放反馈。书签标记保存的搜索任务，星标标记收藏的声音。Classic 与 Studio 均直接显示当前立体声或单声道监听模式，Classic 的音高与速率控件更紧凑。
- **OpenAI 官方**：增加固定使用官方地址的 Responses 供应商选项。已有 Chat 和 Responses 兼容配置继续可用。官方选项通过旧转发服务器时使用既有 Responses 协议。使用新选项保存的配置需要 1.0.4 或更新客户端读取。

# 1.0.3：外观预设、AI Skill 与设置交互

程序 1.0.3 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

已于 2026-11-17 17:49:48 UTC（北京时间 2026-11-18 01:49:48）正式发布 [v1.0.3](https://github.com/Freedragonlancer/AudioLib-Explorer/releases/tag/v1.0.3)，以 `v1.0.2` 为基线使用 PATCH。七份正式产物来自最终 main/tag `130a64429aaa826fef2c8acc0c6168eb95bcad90`，tag object 为 `c8079fd74733a18346ae6998b67d618c3aea9894`；实际平台包验收、十四项线上资产与七份下载校验文件、发布后同一固定安装的 908 个文件／两个 EXE／CLI 1.0.3／隔离启动核验通过，copied=0，工作数据保留。API、资料库写目标、快照范围及完整格式沿用 1.0.2，不新增资料库迁移；审查、范围复用、beta、维护和平台限制见 [1.0.3 发布记录](https://github.com/Freedragonlancer/AudioLib-Explorer/blob/main/doc/Rust_Release_1.0.3.md)。

- **外观与字体**：系统字体、文字颜色、命名预设及推荐主题；增加护眼黑曜、深海蓝、暖砂琥珀和 OLED 黑色表面，保留原始默认／工作室呈现。旧 Forest 设置自动规范化为 Obsidian，保留其他偏好。
- **AI Skill**：供应商、Skill 与文件、搜索行为分别管理；支持三份 Markdown 文档的编辑、启用、预览和文件夹导入导出。仅已保存且启用的方案参与生成，草稿不发送；本地查看副本保留外部修改。
- **设置交互**：全局设置固定标题、分类导航和底部操作，内容独立滚动；修正高缩放、小窗口下的可达性与关闭图标。底部应用保存当前音频／同步草稿并保持打开，关闭仍使用原有草稿确认。
- **保存保护**：修正 Skill 实际保存失败后被无关成功保存清除关闭保护的问题。失败按 Skill、搜索行为、兼容选择和导入分别保留；只有对应保存重试成功或明确放弃，才解除该项保护。
- **兼容边界**：新增 `ai/customization.json`，既有供应商、加密密钥和兼容提示词格式保留。使用超过 2000 字的新 Skill 经旧转发服务器调用时，须同步升级服务器；API v1 与 64 KiB 请求体边界保留。

# 1.0.2：播放与远程安全、主题交互修复

程序 1.0.2 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

已于 2026-11-16 02:47:34 UTC（北京时间 2026-11-16 10:47:34）正式发布 [v1.0.2](https://github.com/Freedragonlancer/AudioLib-Explorer/releases/tag/v1.0.2)，以已发布 `v1.0.1` 为基线使用 PATCH。经 #314／#315 审查和 #316 IPC／OpenAI 补修、#318 文档链接修正，再由 #317 晋升 main。七份正式产物来自 `702366c391d714ea197787e87cd7e25eaf7808b3`，tag object 为 `d72502fc4d5cf763892183cee7e3291c92089876`；实际平台包／启动验收、十四项线上资产与下载校验正文核验通过。发布后同一固定 `local_release/` 已同步核验：908 个包文件与两个 EXE 哈希、CLI 1.0.2 及隔离启动通过，copied=0，正常工作数据保留。API、资料库写目标、快照范围及完整格式沿用 1.0.1，不新增资料库迁移，详见 [1.0.2 发布记录](https://github.com/Freedragonlancer/AudioLib-Explorer/blob/main/doc/Rust_Release_1.0.2.md)。

- **播放与 IPC**：大音频回调分块处理，保留 Seek、EOF 与网络预缓冲行为；显式 IPC Load 取代过期 GUI 选择和远程准备，Metadata 写入继续有序排空。
- **OpenAI 兼容与设置诊断**：官方 OpenAI Chat 请求使用 `max_completion_tokens`；其他兼容供应商保留原有参数。粘贴密钥时清理首尾空白，内部控制字符继续拒绝；模型、地址、密钥及配置边界错误显示明确原因，更换地址或协议仍须重新输入密钥。
- **远程安全**：HTTP 读写请求绑定资料库身份；拒绝错误身份的条件请求和音频续传，保持缓存和同步的完整性校验。服务端令牌跨实例加锁、重载与更新，文件操作移至阻塞 worker。
- **资料库**：厂商导入全程持有管理租约，保留用户标注；仅含 Unicode 空白的标签不再计入有效标签。远程 URL 路径前缀按大小写区分。
- **主题与输入**：修正三个主题的缩放、字号、隐藏侧栏、Studio 操作可达性、控件点击与取消；保留原生按键重复状态和交互焦点边界。
- **构建维护**：中间产物清理保留可验证的部分执行证明，使被占用中断后的同范围清理能够恢复。

Windows 新增定向回归 114 passed；Mac 本轮原生组合 171 passed（原身份 66 与补修 105 分别保留），Linux arm64 199 passed，x64 仿真 126 passed 并通过当前消费者 strict Clippy。beta 完整同步 909,342 条、20/20 流样本通过；828,780 条既有根外记录保留。百万合成记录／100 查询在 Apple M4／OrbStack ARM64 VM、2 CPU、未清空 OS 缓存条件下，缓存感知 P95 102.350 ms、首轮 P95 377.903 ms。性能目标仍为 **P95 latency <500ms for 1M+ records**。OpenAI 真实账户和用户当时唯一失败原因未确认；Mac ad-hoc 不是 Apple 公证，真实 ASIO、声学起音和物理键盘未新增验收。源码复用、失败身份、完整 SHA256 与安装状态见 [1.0.2 发布记录](https://github.com/Freedragonlancer/AudioLib-Explorer/blob/main/doc/Rust_Release_1.0.2.md)。

# 1.0.1：AI 网关转发、收藏与 Windows 修复

程序 1.0.1 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

已于 2026-11-14 11:22:02 UTC（北京时间 19:22:02）正式发布 [v1.0.1](https://github.com/Freedragonlancer/AudioLib-Explorer/releases/tag/v1.0.1)，以已发布 `v1.0.0` 为基线。经 [#308](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/308) 整合、[#310](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/310) 交付边界修正及 [#311](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/311) 文档协调，再由 [#309](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/309) 提升 main。七份正式产物来自 `21a0e1c2fc5de4a23a10f2139459885373f97ada`，tag object 为 `bf4bcf7d5986c47f3afbb9a0c719c370abccf8c5`；各平台包／启动验收、十四项线上资产与校验正文核验通过；发布后固定安装 908 文件及两 EXE 哈希、CLI 1.0.1 与隔离启动同步通过（copied=0），详见 [1.0.1 发布记录](Rust_Release_1.0.1.md)。API、资料库写目标、快照范围及完整格式沿用 1.0.0，不新增资料库迁移。

- **AI 连接与设置**：新增 Magpie 本机及显式私网网关；可选择由音库服务器转发模型获取、测试和生成。服务器默认禁用转发，需要独立令牌及明确上游允许列表，失败不自动直连。未保存供应商与离线词表分开，草稿可恢复；新配置默认 180 秒、允许 2–600 秒，旧超时保留。移除应用内月请求限制与订阅字段，保留旧配置兼容。
- **推荐与反馈**：包含 beta #303–#306 的 Go DeepSeek 修正、主声音／分层区分、主声音最多 6 项且有效分层时总计最多 8 项、自适应顶栏与当前模型／失败提示。
- **收藏与定位**：#299 与 #302 的行收藏立即保存、未提交标签／备注保留、当前目录收藏筛选及重启回归；#296 使用实际绝对音频路径定位文件，拒绝无效或不适用的远程路径。
- **播放与 Metadata**：纳入 #292／#300 的试听标记、失焦取消和晚到播放保护，以及 #297 的 GBK／Shift-JIS WAV INFO／bext 文本解码；原始音频保持不变。
- **凭据与更新器**：音库服务器令牌绑定 API 地址，部分保存失败时隔离错配凭据并保留修复资料；#301 修正 Windows 更新 helper 早期失败恢复、成功阶段清理和持锁保留。
- **工具与说明**：整合本地 Cargo 缓存／临时目录路由、租约及成功后中间产物清理；保留按实际改动选择验证的流程。#298 更新中英文主页截图。

Windows 101 项定向源码测试与 10 项数据安全检查、Mac／Linux 受影响源码检查及 beta 完整冒烟通过；原始执行、失败与复用身份分别保留。beta 快照 909,342 条，20 个授权流样本通过；当前一根范围内 80,562、范围外 828,780，missing=0 且未变，不能据此声称全库均在配置根内或都已流读取。Mac ad-hoc 不是 Apple 公证，Linux x64／Docker amd64 使用 ARM64 主机上的 x64 仿真；完整 SHA256、覆盖与安装状态见发布记录。

# 1.0.0：AI 智能搜索与播放可靠性

程序 1.0.0 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

已于 2026-11-13 02:17:52 UTC（北京时间 10:17:52）正式发布 [v1.0.0](https://github.com/Freedragonlancer/AudioLib-Explorer/releases/tag/v1.0.0)。七份正式 payload 来自 main/tag `1fc6f825520bdf24d01e2889dbcc7c96831be04c`，经 [#291](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/291) 从已验收 beta 晋升。API、资料库写目标、快照读取范围和完整格式沿用 0.9.6，包括已有 `audio_sources:1` / af1 边界，不引入新的资料库迁移。源码复用、平台验收、十四资产及发布后固定安装同步见 [1.0.0 发布记录](https://github.com/Freedragonlancer/AudioLib-Explorer/blob/main/doc/Rust_Release_1.0.0.md)。

- **AI 智能搜索**：本地关键词、UCS 与素材配方检索，默认及自定义提示词；支持通用 LLM、Jev 类型化决策、OpenCode Go 与 DeepSeek 等协议。设置入口集中供应商与 Skill／预设，合法已保存配置下侧栏默认收起；供应商支持保存前获取模型和测试，会话草稿独立保留。Jev 增加关键词／UCS／配方结构化召回，候选与真实模式及输出上限一致，并限制请求体预算；Windows 密钥使用当前用户 DPAPI，其他平台暂只保留会话密钥。
- **推荐与搜索任务**：按当前目录、范围和筛选实际核验候选，最多展示五个、每项最多两个英文关键词，首项保留单关键词。tag 正文在当前任务搜索，右缘“+”沿用当前条件新建独立任务，无需再次调用供应商，按钮提供独立点击及缩放反馈。默认生成后由用户选择执行；可显式查询全部五项，或勾选自动创建最多三项任务。目录过滤保留已完成推荐，在途旧响应与跨资料库结果仍拒绝；普通 query 草稿不再阻断合法推荐，来源引用必须属于本次提供的参考条目。
- **界面与音频反馈**：可收展 AI 侧栏、横向推荐标签、固定底部操作与原生窗口状态栏；Classic 播放器压缩空闲区域。GUI 等待实际音频确认，分别显示准备、NAS 首响应与缓冲进度，成功或取消后结束；过期素材／来源消息不覆盖新反馈。关闭恢复提示和内部一致性刷新保留原搜索作用域，真实执行错误仍显示。
- **RIFF 兼容**：兼容父 RIFF size 误将八字节头计入、且子块结构完整的文件；保留实际截断、内部越界、错误布局及 RF64/BW64 边界检查，不改写音频。
- **发布工具**：Windows 原生计划支持明确的固定安装目的地和版本清单；草稿续传核对完整资产身份，只上传缺失项，显式发布前再次验证。稳定模块按实际影响选择检查，保留原始验证身份。

使用方法见 [AI 智能搜索](https://github.com/Freedragonlancer/AudioLib-Explorer/blob/v1.0.0/doc/Rust_AI_Search.md)。七份归档、十四项线上 digest 与七份下载校验文件均已核验；同一 `local_release/` 的 908 文件、CLI 1.0.0 及发布后隔离启动通过。Mac ad-hoc 不是 Apple 公证，Linux x64／Docker amd64 使用 ARM64 主机仿真；真实供应商账户、Jev 语义／阈值、真实休眠 NAS、ASIO 硬件和声学起音延迟仍未新增验收。发布后工具 #290 和 tag 冻结后 beta 的 #292 不属于本版。以下历史发布记录保持原身份，后续文档不移动 tag 或重建原字节。

# 0.9.6：分页偏好与搜索历史导航

程序 0.9.6 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

已于 2026-11-11 07:40:41 UTC（北京时间 15:40:41）正式发布 [v0.9.6](https://github.com/Freedragonlancer/AudioLib-Explorer/releases/tag/v0.9.6)，以 `v0.9.5` 为基线使用 PATCH。功能来自 [#271](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/271)、[#272](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/272)，经 [#273](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/273) 功能晋升和 [#274](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/274)、[#275](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/275) 升版，七份正式 payload 来自最终 main/tag `460629144d6a0df24af9c69303c9409c38efbde2`。API、普通本地与专用服务端写目标、快照读取范围及完整格式目录沿用 0.9.5，包括已有 `audio_sources:1` / af1 边界。详见 [0.9.6 发布记录](Rust_Release_0.9.6.md)。

- **分页偏好**：全局设置 → 搜索和任务新增可选分页，每页可设置 1–1000 条，默认 200。原有设置继续使用连续浏览、200 条分段和最多 600 行窗口；切换模式保留搜索条件、筛选、排序与记录选择。
- **侧栏与恢复**：三个主题均保存音效库侧栏的显示状态，重启后恢复，并保留隐藏前的宽度；修正恢复卡的指针热区，使实际鼠标点击能够触发卡片操作。
- **搜索历史**：每个打开的任务独立保留最多 20 条会话内搜索历史，包含当前条目。搜索框旁的后退、前进按钮恢复关键词、字段范围、目录、筛选、排序及浏览位置；后退后执行新搜索会替换该任务的前进分支。历史不跨应用重启保存，重启后从恢复的当前搜索条件开始。
- **搜索工具栏**：字段范围移至音效库 → 搜索字段范围菜单，当前项显示勾选；更新前进、后退按钮图形，搜索框保留一个原生清空 X。
- **发布工具**：`release-create.sh` 新增显式 `--draft`，可创建未发布草稿；原正式发布和预发布命名规则保持不变。

七份正式归档、十四项线上资产与 SHA256、七份下载校验正文及正式发布身份均已核验。Windows 固定 `local_release/` 已更新，907 个包文件、CLI 0.9.6 与隔离启动通过；发布后安装身份与缓存维护见发布记录。内部 Linux arm64 原生包仅供 Docker 输入。Mac ad-hoc 签名不是 Apple 公证；Linux x64 / Docker amd64 使用 ARM64 主机仿真，真实 ASIO 硬件、声学起音与真实 DAW 拖出未新增验收。源码检查复用原始身份，保留最初失败与相关修复后通过的记录。

# 0.9.5：统一菜单与 Waveform 选区试听、切片

程序 0.9.5 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

已于 2026-11-10 14:34:54 UTC（北京时间 22:34:54）正式发布 [v0.9.5](https://github.com/Freedragonlancer/AudioLib-Explorer/releases/tag/v0.9.5)，以 `v0.9.4` 为基线使用 PATCH。经 [#267](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/267)、[#268](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/268) 完成 beta 验收和 main 提升；七份正式 payload 来自 main `7d7a60bad31d8640441b16de0d558d3a4211a0e0`。构建、本地验收、十四项线上资产与校验正文、发布后固定安装身份同步均通过，详见 [0.9.5 发布记录](Rust_Release_0.9.5.md)。API、写目标、快照读取范围及完整格式目录沿用 0.9.4，包括已有 `audio_sources:1` / af1 边界。

- **菜单与设置**：三个主题使用统一的平台菜单栏，提供 View / 视图下的主题、语言和侧栏入口。全局设置按用途分组，音频与同步草稿分别管理；保留已有偏好与播放上下文。搜索工具栏和来源状态提示在窄窗口中保持可用。
- **紧凑搜索标签**：关键词和目录使用同一行的紧凑文本，关键词优先，目录仅在不挤压关键词时出现；标签文本靠左，完整条件仍可悬停查看。
- **Waveform 选区试听**：经典与现代播放器支持正向或反向框选、端点调整、Shift 重新框选与 Esc 取消。选区绑定当前显示的声音，按原素材采样帧保存；松开后试听该范围，Stop、播放结束后重播和循环遵循选区边界。
- **原素材 WAV 切片**：拖出选区时后台准备 WAV，保留原采样率和全部源声道，忽略试听的 Pitch、Rate、Mono 与音量。原生目标接受复制后保留独立的编号文件，不覆盖已有输出；未交付的文件按拥有边界清理。输出仅重建必要音频结构，不复制源文件的描述、封面、cue、BEXT、iXML 或未知厂商块；源音频与资料库 Metadata、用户标注不变。
- **来源与反馈**：远程切片使用与显示版本一致的原始音频，绑定强 ETag、长度和版本凭据；原件不可验证或已变化时拒绝切片，不使用低质量预览代替。Waveform 增加匹配操作状态的原生光标与准备进度，光标大小随系统 DPI，保持独立于应用缩放。
- **音频与诊断**：配对销毁原生 SoundTouch 处理器，修复 Windows 包装层遗漏析构导致的缓冲积累；原生版本与试听算法保持不变。同步 Rust panic 记录省略 panic payload、配置和运行参数，原生崩溃仍需对应系统证据。
- **发布工具**：在构建前预检实际目标及 feature 所选依赖的精确许可证材料，缺件时阻止继续构建；打包与运行验收保留各自的许可证检查。

七个正式归档及其 SHA256 共十四项线上资产已核验；内部 Linux arm64 原生包仅供 Docker 输入。Mac 已新增严格 Clippy、180 项音频与 93 项 Waveform 测试，并通过最终包的原生运行及 Quit；Windows 固定安装 verified=907、copied=23，CLI 0.9.5 与隔离启动通过，发布后全文件身份再次复核。Windows server 真实服务优雅关闭、Explorer/Finder/DAW 跨程序拖出、真实 ASIO 硬件和声学起音延迟未测；Mac ad-hoc 签名不是 Apple 公证，Linux x64/Docker amd64 验收使用 ARM64 主机仿真。

# 0.9.4：新音频源格式与自适应搜索任务标签

程序 0.9.4 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

已于 2026-11-08 15:28:34 UTC 正式发布 [v0.9.4](https://github.com/Freedragonlancer/AudioLib-Explorer/releases/tag/v0.9.4)，以 `v0.9.3` 为基线。功能来自 [#255](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/255)、[#256](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/256)，经 [#257](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/257)、[#258](https://github.com/Freedragonlancer/AudioLib-Explorer/pull/258) 提升至 main `f6adb2bd777d4db78d43cbdcee626153592c1482`。七份正式 payload、十四项资产、线上 digest/校验正文和发布后固定安装同步通过，详见 [0.9.4 发布记录](Rust_Release_0.9.4.md)。后续文档提交不改变二进制源码或标签身份。

- **扫描与 Metadata**：默认扫描新增 `.mp3`、`.aif`、`.aiff`、`.bwf`；根据实际容器字节识别格式。MP3 提取有界 ID3 文本、重复及未知字段、可选封面和 ID3v1 fallback；AIFF 提取 NAME/AUTH/ANNO/COMT/ID3，并支持明确的 AIFF/AIFC PCM/float 子集。用户标签、备注、收藏等标注保持独立。
- **RIFF 边界**：子块遍历限制在 RIFF 或 RF64/BW64 的父容器声明范围内，容器外私有尾信息不再使合法音频误报截断；真正的音频块越界、内部结构异常及错误 PCM 布局仍拒绝。
- **原文件试听**：非 WAV 远程试听使用原始 `/stream` 字节。MP3 采用实际完整帧计数与已验证的 gapless trim；解码器内存中的可信信息帧避免坏 Xing/Info 字段覆盖准确时长，不改写源文件、HTTP 内容或下载缓存。AIFF 使用明确的字节序、signed PCM 和 float 布局，seek 与 Waveform 共用解码路径。本版不承诺新的实际播放启动延迟或主观音质测量结果。
- **兼容边界**：首次成功写入新增音频源时，同一事务启用必需 feature `audio_sources:1`。完整格式新增 `ale-s8-cld1-t3-m2-p1-a1-af1` / `ale-s9-cld1-t3-m2-p1-a1-sd1-af1`；未启用扩展源的库保持原格式，schema 数字不变。旧客户端不能凭 schema 8/9 放行 af1；既有 schema-9 WAV-only 兼容投影继续排除新增容器。共享本地库启用新源前须关闭旧版读写实例。
- **搜索任务标签**：标签先均分可用宽度，最窄为 100% UI scale 下 144 逻辑像素，再进入横向滚动；滚动条保留独立底部空间。关键词优先显示，前缀和目录只在不挤压关键词时出现。
- **构建缓存工具**：修正隐藏所有权标记的读取，并加入真实 Hidden 标记的预览、清理及 release 输出保留回归；不扩大清理权限或外部缓存的认领范围。

升级前保留受支持的资料库备份；先升级需要访问新源的客户端和服务端，再进行扫描。启用 af1 后，回退旧程序须使用兼容的备份或受支持的只读投影，不能手工移除 feature 标记。旧 `v0.9.3` 的两份客户端替换身份继续按原发布记录保留，不在本版重新计算为新功能。

# 0.9.3：Waveform、播放反馈与连续浏览修复

程序 0.9.3 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

已于 2026-11-07 发布 [v0.9.3](https://github.com/Freedragonlancer/AudioLib-Explorer/releases/tag/v0.9.3)，以 `v0.9.2` 为基线。完整格式保持 `ale-s8-cld1-t3-m2-p1-a1` / 服务端 `ale-s9-cld1-t3-m2-p1-a1-sd1`，不引入数据库迁移。正式资产、SHA256 及验收边界见 [0.9.3 发布记录](https://github.com/Freedragonlancer/AudioLib-Explorer/blob/beta/doc/Rust_Release_0.9.3.md)。

两个客户端于 2026-11-07 20:44:57（北京时间）按用户明确授权替换：Windows x64 / macOS arm64 客户端来自 main `81ac352fdd73a009197a1442887dc65256aca302`，原 tag `v0.9.3` 仍指向 `5ca7e59c7fcadc22043f0a030c8d496854809b23`。其余五份归档与各自校验文件（共十项资产）保持原始发布字节。已安装 `0.9.3` 的用户需手动重新下载客户端更新，同版本不会再次弹出更新提示；Mac 包继续为 ad-hoc 签名，未经 Apple 公证。新旧客户端 SHA256 和各平台实际验收结果见发布记录。

- **Waveform（#239）**：修复已播放区域在不同 DPI 和缩放位置出现细接缝的问题，保持连续的播放进度着色。
- **播放反馈（#239；客户端替换 #246 / #247）**：Classic 播放、暂停、停止、循环和 Mono 统一移除激活下划线，使用边框与底色表达状态；保留键盘、启用条件和无障碍选中状态。
- **连续浏览（借鉴 #185 的空页处理）**：服务器移除记录后，连续浏览会越过被隐藏的整页结果，保留前后导航、任务切换与恢复位置。导航失败时保留当前结果；后台资料库变化时重新读取，避免续查遗漏或重复。
- **备份与打包（#241 / #243）**：仅对新建的自有 WAL 备份完成独立镜像收尾，源库保持只读；补齐 Mac 实际依赖的精确版本许可证材料及校验出处。

本次不改变源 WAV、Metadata 存储格式、HTTP API 或服务端写目标。发布范围包括 Windows x64 / Mac arm64 客户端，Windows x64 / Mac arm64 / Linux x64 服务端，以及 Docker linux/amd64 / linux/arm64，共七个归档及各自 SHA256。执行进度与平台覆盖见上述发布记录。

# 0.9.2：服务器模式重启后保留封面，并避免对当前客户端误弹升级窗

程序 0.9.2 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

已发布。以已发布的 `v0.9.1` 为基线。完整格式保持 `ale-s8-cld1-t3-m2-p1-a1` / 服务端 `ale-s9-cld1-t3-m2-p1-a1-sd1`，不引入数据库迁移。

- **服务器模式封面与启动同步（#236）**：打开上次缓存快照后就会请求 `/capabilities`，不再只在点同步成功后才拉取。在 capabilities 尚未就绪时继续使用已经读到的磁盘封面，避免重启后封面空白、必须再同步一次。
- **升级提示**：GET `/capabilities` 带上兼容头；当正在运行的客户端已经达到 `min_client_version` 时，不再弹出 Software update 窗口。

本次不改变源 WAV、Metadata 存储格式、HTTP API 或服务端写目标。

# 0.9.1：sidecar-v1 跨子目录与 Docs/Sounds 兄弟目录匹配

程序 0.9.1 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

已发布。以已发布的 `v0.9.0` 为基线。完整格式保持 `ale-s8-cld1-t3-m2-p1-a1` / 服务端 `ale-s9-cld1-t3-m2-p1-a1-sd1`，不引入数据库迁移。

- **扫描 sidecar-v1 表格匹配（#233）**：自动发现的 CSV/TSV/XLS/XLSX 在匹配 WAV 时，可覆盖表格目录子树，以及扫描根下同 stem 的 `{stem}--Docs` / `{stem}--Sounds*` 兄弟目录。
- 仅当表格所在目录本身是 `{stem}--Docs` 或 `{stem}--Sounds*` 时，才扩展到同 stem 兄弟；并排不同 pack 不会交叉匹配。
- 身份与文件名校验不变；范围内重名 basename 仍视为歧义；不会按 basename 搜索资料库根。

本次不改变源 WAV、Metadata 存储格式、HTTP API 或服务端写目标。

# 0.9.0：扩展搜索与 Metadata 来源

程序 0.9.0 | API /api/v1/ | 本地写 schema 8 | 服务端迁移 schema 9 | 快照兼容 3..=9

已发布。进度和证据见 [发布准备](Rust_Release_0.9.0.md)。下文已发布 0.8.7 的历史格式与身份保持原样。

- **路径可搜（#204）**：新增目录段与祖先目录搜索，支持中文分词；提供主字段、
  仅文件名、仅路径、全部四种范围。全部支持主字段与路径之间的 AND 组合；
  仅路径中的每个词都必须命中目录。范围随搜索任务保存，筛选、排序和翻页保持一致。
- **Vorbis 标签（#205）**：扫描 FLAC、Ogg Vorbis/FLAC 与 OGA，保留重复、中文及未知文本标签，
  接通 Metadata 显示和搜索。存量文件可重新提取，保留用户标注；图片不进入 FTS5。
  随包支持 FLAC/Ogg Vorbis 解码试听，Opus 仅支持标签探测。
- **厂商表格（#206）**：导入 CSV/TSV、BIFF XLS 与 XLSX，支持编码/BOM、表头、多个 sheet、
  列映射和模板。先预览，再按相对路径或文件名匹配；歧义候选可分页并明确确认。
  提交提供批次、进度、取消/续传、历史和回滚；保留原始来源及用户标注，厂商文本可搜索。
  本地和有管理权限的服务端导入使用同一业务契约。
  扫描还会自动发现同目录CSV/TSV/XLS/XLSX，仅关联本轮成功扫描的唯一WAV；先完整解析，
  再分批补充Metadata，按嵌入及手动来源去重并保留独立用户标注。完整关联的表格变更会更新自身贡献；
  存在未匹配或歧义时保留该来源全部旧贡献并加入安全新值，修正表格或显式回滚后可收敛。
  损坏、空表或暂时缺失不会自动删除最后有效Metadata，增量重扫支持仅表格变化及新WAV。
- **客户端与服务端迁移**：普通本地库继续写 schema8，目录索引准备不冒充 schema9 转换。
  服务端由显式迁移发布 schema9，提供备份、进度、取消/恢复和回滚；新客户端读取校验过的
  schema8/9 快照，支持 Metadata 增量与离线重开。过渡期默认保留旧客户端的 WAV-only schema8 派生快照。
- **配套界面**：现代主题提供迁移管理、厂商导入和刷新入口；升级提示按库身份去重。
  保留 Default v2 与播放器反馈改进。

迁移顺序为先更新可读 schema8/9 的客户端，再更新处于 deferred 状态的服务端，最后由管理员
显式启动迁移。首个包含独立迁移工具的服务端包须手动引导安装，旧更新器会拒绝新布局。
数据库回退必须配合匹配的备份及新写入保护；详情见发布准备中的操作和恢复方案。

# 0.8.7：30 个搜索任务、主题切换与播放重绘

程序 0.8.7 | API /api/v1/ | schema 8 | 快照兼容 3..=8

以已发布的 `v0.8.6` 为基线，完整格式保持 `ale-s8-cld1-t3-m2-p1-a1`，不引入数据库迁移。

- 搜索任务最多可同时打开 30 个，新安装默认上限为 30；保留已保存的个人上限（包括 6），可在外观设置中调整。达到上限时不替换已有任务。
- 两种主题的任务栏在溢出时提供左右翻页箭头，新建和激活任务自动显示对应标签；新建 `+` 固定在滚动区旁，任务较多时仍可直接操作。
- 个人工作区保留任务顺序、当前任务与浏览状态；工作区格式版本仍为 2。旧客户端无法读取超过 6 个任务的工作区时保留原文件并只读回退，防止降级覆盖丢失任务。
- 恢复 Default 默认播放器，并新增可在外观设置中切换的 Studio 工作台；保留现有试听、Waveform、界面缩放、音量和音高/速率状态。
- 修复主题切换时的输入反馈、焦点和 Waveform 来源归属；切换时保留选择、滚动位置及播放上下文。
- 区分搜索任务与主题工作台的视图恢复，修复结果追加或远程/本地模式切换后的列表滚动回退；保留小数行位置及目录、筛选和详情面板的独立位置，并避免过期来源覆盖当前视图。
- Studio 使用细播放头和可见的播放/暂停按钮过渡；播放区域分块绘制，工作台背景预先栅格化，减少持续播放时的软件重绘开销。
- Windows 按原生窗口曝光情况请求完整重绘，持续播放使用局部重绘；保留恢复、调整大小与遮挡后的画面恢复路径。
- 修复 Windows Common Controls v6 加载依赖，避免桌面程序在进入主界面前启动失败。
- 本地 beta 安装使用独立开发身份，防止自动更新误跳转到已发布的旧稳定包；新增可续跑的本地发布管线与有预算的编译缓存维护。
- 原生窗口重绘验证可分别选择 Default / Studio，Studio 使用独立报告，避免后运行的主题覆盖先前结果。

本轮所选源码检查、交付、原生验收、beta 门禁及最终多平台产物验收已完成，[v0.8.7 正式 Release](https://github.com/Freedragonlancer/AudioLib-Explorer/releases/tag/v0.8.7) 已发布七个归档及各自 SHA256，共十四项资产。标签与实际产物源码冻结为 `b5a98ff98fed501aafff0f6a4ef5015c8b4d435d`；后续 main `d0168f74182f52f493adb2a3b1fc9af0f3ec4eac` 仅整合验收工具和流程记录，没有移动标签或重建已验收产物。范围、历史失败及各项实测身份见 [0.8.7 发布记录](https://github.com/Freedragonlancer/AudioLib-Explorer/blob/main/doc/Rust_Release_0.8.7.md)。源 WAV、Metadata、资料库格式和服务端 API 沿用现有契约。

Mac 客户端使用 ad-hoc 签名，未经 Apple 公证；Linux x64 服务端与 Docker linux/amd64 在 ARM64 主机的 AMD64 仿真环境验收，未覆盖物理 x64 硬件。没有新增声学输出延迟测量或真实 ASIO 硬件试验。

# 0.8.6：连续浏览与试听播放条

程序 0.8.6 | API /api/v1/ | schema 8 | 快照兼容 3..=8

以已发布的 `v0.8.5` 为基线，完整格式保持 `ale-s8-cld1-t3-m2-p1-a1`，不引入数据库迁移。

- 搜索结果支持连续滚动和按需加载；跨页选择、键盘导航及搜索任务恢复保留当前位置，减少分页打断。
- 完善音效库初始化和迁移进度提示，在耗时操作中显示当前阶段。
- 试听播放条明确显示加载、就绪、播放、暂停、结束、错误和缺失文件状态；加载失败可重试，缺失 WAV 可通过现有重新关联流程修复引用。
- Waveform 支持拖动预览和定位、悬停时间、整刻度时间尺及支持 Tab、方向键与 Home/End 的缩放概览；播放超出当前可见范围时翻页跟随，手动浏览后保留用户视图。
- 增加静音后恢复原音量、音量滚轮和键盘调整、无效音高或速度输入提示，以及输出设备与欠载反馈；统一控制反馈与过渡动画。

本次不改变源 WAV、Metadata、资料库格式或服务端 API。正式资产保持七个归档及各自 SHA256；各平台最终提交身份、自动验收和已知覆盖限制随实际发布记录提供。

# 0.8.5：服务端封面可靠性与 Windows 服务端

程序 0.8.5 | API /api/v1/ | schema 8 | 快照兼容 3..=8

以已发布的 `v0.8.4` 为基线，完整格式保持 `ale-s8-cld1-t3-m2-p1-a1`，不引入数据库迁移。

- 新增 Windows x64 原生服务端 ZIP 及 SHA256；与现有六个平台归档一起，正式发布要求七个归档、十四个资产。服务端通过 `--config` 或 `AUDIOLIB_SERVER_CONFIG` 读取显式配置；建议把配置、资料库与运行数据部署在 `%ProgramData%\AudioLibServer`，与程序文件分开。Windows 服务安装与管理仍属后续工作。
- 修复从服务器模式返回本地模式后结果列表无法滚动的问题；恢复搜索任务时同步校正列表滚动位置和请求状态。
- 服务器目录封面繁忙时，客户端按受控等待时间重试，保留当前内容并避免误报需要同步快照；来源切换和关闭时取消过期任务。
- 服务端对短时封面任务排队，返回一致的重试提示；拒绝被截断的封面缓存，重新生成有效内容，避免把残缺图片交给客户端。
- 统一未授权 GET/HEAD 响应的 Bearer 认证头，并修正令牌管理提示；API 路径、权限与快照格式保持原契约。
- HTTP 读取遇到系统调用中断（`EINTR`）时，在同一请求内继续读取，保留原有取消状态和超时期限，避免信号中断造成过早的网络错误。
- 修正 macOS 服务端部署的停止、等待退出、替换和启动顺序，并在启动检查中明确预期提交；保留已有 launcher 的文件访问授权和失败回滚机制。

Windows 服务端不会捆绑 ffmpeg；需要 FLAC 预览时，应在配置中填写本机 `ffmpeg.exe` 的绝对路径。Windows 客户端和原生服务端沿用各自的更新器，Mac 客户端手动更新，Docker 通过替换镜像更新。

本轮 beta、人工 GUI、各平台本地验收与正式产物身份以对应发布记录为准；历史 0.8.4 验收不替代本轮结果。

# 0.8.4：目录箭头与 Linux / Docker 服务端

程序 0.8.4 | API /api/v1/ | schema 8 | 快照兼容 3..=8

以已发布的 `v0.8.3` 为基线，完整格式保持 `ale-s8-cld1-t3-m2-p1-a1`，不引入数据库迁移。

- 优化 Folders / Libraries 标题的矢量箭头；展开朝下、收起朝右，保留整行点击、键盘操作及展开状态和高度比例的持久化。
- 新增 Linux x64 原生服务端归档，以及 Docker linux/amd64、linux/arm64 离线镜像；每个归档附 SHA256。Linux arm64 原生包作为 Docker 内部输入构建、验证，不单独作为 Release 资产发布。
- Docker 正式镜像只消费已验收的公开 Linux 包，包含程序、版本标记和 Rust 依赖许可证，不复制工作资料库、设置或 Git 元数据。镜像使用 UID/GID 10001、只读根文件系统及只读音频目录，运行数据保存在独立 `/data` 卷。
- 容器使用镜像替换更新，禁用程序内二进制更新。Mac arm64 与 Linux x64 原生服务端沿用管理页面更新；Windows 客户端与 Mac 客户端的更新方式不变。
- 发布资产从 0.8.3 的六项扩展为十二项；既有版本的标签、归档和历史校验规则保持原样。

Linux 与 Docker 的构建、离线导入、Compose 和验收流程见 [Linux 与 Docker 交付](Rust_Linux_Docker_Release.md)。正式包的最终提交、实测平台、beta 与人工验收结果以对应 GitHub Release 说明和产物为准。

# 0.8.3：目录分区与 macOS 客户端

程序 0.8.3 | API /api/v1/ | schema 8 | 快照兼容 3..=8

以已发布的 `v0.8.2` 为基线，完整格式保持 `ale-s8-cld1-t3-m2-p1-a1`。
本次不引入数据库迁移；Metadata、源 WAV 和服务器接口沿用现有契约。

- 左侧 Folders 与 Libraries 标题支持独立展开、收起；收起一侧后，另一侧利用剩余空间。
- 双展开时可拖动中间分隔条调整高度，也可在分隔条获得焦点后用上下方向键微调。
- 自动保存展开状态与高度比例，保留当前目录和音效库筛选、选择及目录滚动位置；
  小窗口和界面缩放下为两个展开列表各保留至少两行。
- 新增 macOS arm64 客户端适配与 `.app` 打包流程，包含桌面、CLI、图标、公共文档和
  许可证；初期通过下载 ZIP、关闭应用并替换 bundle 的方式手动安装和更新。
- Mac 素材库、设置、日志和缓存默认位于 `~/Library/Application Support/AudioLibExplorer/v1`；
  经包标记验证的 beta/rc 使用独立 `beta` 目录。显式 `AUDIOLIB_DATA_DIR` 最优先，
  `AUDIOLIB_BETA_DATA_DIR` 仅覆盖合法 beta 包；损坏或不匹配的标记拒绝启动。
  保留已配置的资料库路径，不自动迁移或删除此前未发布开发版的数据。
- Mac 文件夹、打开和保存窗口使用系统原生选择器；取消后保留原输入。支持访达定位
  本地文件和打开文件夹，启动失败提供可见错误提示。
- Mac 音频设置使用 CoreAudio；导入 ASIO 设置时改用默认 CoreAudio 输出，并重置
  设备、缓冲和采样率策略。CoreAudio 的可恢复 `Xrun` 计入欠载，`RealtimeDenied`
  不再直接中断播放；设备丢失、流失效等真正错误仍保留失败状态。
- Mac 原生退出（App 菜单、Cmd+Q、Dock）进入现有关闭流程，在退出前保存排队的
  Metadata 草稿并等待扫描和文件选择工作安全完成；新增隔离合成库的原生退出持久化回归。
- 发布资产由原先两个包、四个文件扩展为 Windows 客户端、Mac 客户端、Mac 服务端
  三个包及各自 SHA256，共六个文件。Mac 客户端包名为
  `AudioLibExplorer-<tag>-macos-arm64.zip`；历史版本资产规则及既有更新器边界保留。

Mac 客户端首次分发使用的默认签名为 ad-hoc，未经 Apple 公证。侧栏交互已完成人工
界面验收；Mac 候选的原生构建、签名、隔离启动、退出持久化与包边界验收已经实际
通过。提交对应的开发验证见[验证报告](Rust_Validation.md)；正式包的最终提交、
beta 验收与发布结果以对应 GitHub Release 的说明和产物为准。

# 0.8.2：交叉索引导航修复

程序 0.8.2 | API /api/v1/ | schema 8 | 快照兼容 3..=8

完整格式保持 `ale-s8-cld1-t3-m2-p1-a1`，Metadata 仍为原始 JSON TEXT，
不压缩 Metadata。已使用 0.8.1 的 schema 8 库无需新增数据库迁移；
更早库和快照仍按原有受保护迁移及 owned copy 升级规则处理。

变更：

- 修复旧客户端升级时被新增文档阻止的问题。Windows 客户端及服务器包保持
  v0.7.8 更新器可识别的文件布局，新增专题文档使用在线链接；打包前校验冻结的
  旧版本文件清单，避免再次生成当前更新器接受、旧更新器拒绝的发布包。
  原 v0.8.1 包的 `Non-public update file` 故障及手动升级方式见[自动更新](Rust_Auto_Update.md)。
- 修复“搜索关键词 → 选择音效库 → 全部声音”后文件夹索引仍限于旧音效库的问题。
  全部声音同步清除路径和 Album 范围，以及保留在任务中的失效专辑绑定；
  保留关键词、标签、采样率等其他过滤条件，收藏入口保留其收藏条件。
- 全部声音的高亮同时检查路径和 Album 筛选，避免仍限定某个音效库时显示成全库状态。
- 修复小窗口中音效库列表挤掉文件夹索引的问题。目录树和音效库列表共享侧栏高度，
  各自保留可见行及独立滚动区域；无需最大化窗口即可继续交叉索引。
- 修复无效时长等筛选阻止检索后，切换路径、音效库或全部声音再恢复搜索任务时，
  将旧范围的结果缓存误用于新范围的问题。显式导航先失效旧结果缓存，恢复失败的保护仍保留。
- 本地库与服务器模式的只读快照使用相同导航规则。目录索引保留关键词和音效库条件、
  忽略自身目录范围；音效库索引保留关键词和目录条件、忽略自身音效库范围。
  不改写源 WAV、Metadata 或服务端协议。

交叉索引修复候选 `2b6d57e` 的本地库与只读快照回归、58 项相关测试、严格 Clippy、
默认 ASIO 构建及固定安装验证已有独立记录；0.8.2 的完整发布校验、beta 人工验收和
最终产物验证单独记录，不以候选版本报告替代。见[验证报告](Rust_Validation.md)。

# 0.8.1：共享专辑、封面与播放修复

程序 0.8.1 | API /api/v1/ | schema 8 | 快照兼容 3..=8

完整格式：`ale-s8-cld1-t3-m2-p1-a1`；必需 feature 包括 `album_entities=1`。
Metadata 压缩暂缓，新库、扫描、迁移输出与新服务端快照保持原始 JSON TEXT；
快照外层 zstd 传输保留。

变更：

- 专辑成为共享实体，WAV 通过 `album_id` 归属。优先使用内嵌 Metadata 的 Library；
  缺失时使用已注册扫描根下第一层音效库目录，根中直接存放的 WAV 使用根本身。
  支持的根目录重新关联保留实体身份；同一共享专辑的封面按 WAV 的直接父目录区分，
  同目录成员共享图片，其他子目录独立取图，不拆分 Album 实体。
- 本地与服务器模式支持显示开关、指定/替换图片、隐藏、恢复内嵌封面、重新加载和
  清理生成缓存。自定义图片与隐藏标记属于本机偏好，独立于可丢弃缓存；图片不进入
  数据库、FTS5 或快照，操作不修改源 WAV。手动选择也按当前专辑的直接父目录隔离；
  旧全专辑选择保持只读继承，目录显式指定或隐藏优先，恢复目录默认会忽略旧继承，
  使用该目录的内嵌图片，不删除其他目录仍可继承的偏好。旧选择冲突保留原文件。
- 服务端按可选 `album_folder_artwork=1` 能力提供目录封面，校验库身份、专辑 namespace、
  目录身份和 ETag；仍使用 schema 8，不引入 schema 9。旧来源只使用当前直接目录内的
  受控候选，客户端生成的旧快照实体 ID 不冒充服务端 ID，也不借用其他目录的封面。
- 支持有效 BOOM SMED Picture 标签中的内嵌图片，保留 ID3 APIC 兼容；同名 Library 的
  Construction Kit 与 Designed 可显示各自不同的海报，SMED-only 成员也可提供目录封面。
- Metadata 保留原始 JSON TEXT、未知字段及字节内容，公开 DTO/API 不变。
  旧实验 `a1-z1` 保留严格只读解码；其本地/服务端写入口先通过 owned 转换恢复 TEXT，
  保持库 namespace、专辑身份和引用。旧压缩比例及性能结果仅为已暂缓方案的历史证据，
  本候选将重新验收；详见[共享专辑与存储](https://github.com/Freedragonlancer/AudioLib-Explorer/blob/main/doc/Rust_Shared_Albums.md)。
- 库 namespace 和专辑高水位防止错误继承封面：备份/恢复保留身份并避免复用已分配 ID；
  显式导入为另一个库时使用新 namespace。旧本地偏好 alias 仅记录明确的本地旧库升级。
- 搜索任务保存专辑语义和 namespace，服务器升级后先重绑再检索；失效条件保留并提示
  重新选择，重号专辑不会被误选。个人工作区无损读取格式 1、保存为格式 2，旧程序
  会拒绝新格式，避免忽略新增过滤条件；日常用户数据目录仍保持 `v1`。
- 修复封面任务的来源与关闭竞态、缺失成员重新选择、重新关联及搜索刷新后的封面恢复。
  手动写入按接收时的目标完成，真实保存错误可见；慢 WAV/HTTP 不占住缓存锁。
- 播放回归覆盖虚拟 HTTP 源经过真实引擎 Load/Seek/Stop。先前调查确认旧服务曾等待
  macOS 文件/网络宗卷授权；部署继续保留持有授权的既有 launcher。

升级与回退：

- 本次发布基线是最后实际公开的 `v0.7.8`；`v0.8.0` 的 Release 已撤回，原标签保留不移动。
  `check-release.ps1` 对 0.8.1 默认使用 `v0.7.8`，显式 `-BaseTag` 仍优先；未来版本规则不变。
- schema 6/7 可写库通过受保护的备份、owned candidate、完整业务摘要和原子发布迁移到 8。
  Metadata、标注、播放列表、扫描历史和未知扩展数据保留，不重扫源 WAV。
  不支持的未知结构依赖会明确阻断，原始库保持不变；已创建的回退备份保留。
- schema 3–7 远程镜像在客户端 owned copy 中升级为共享专辑投影；原始只读快照不变。
  原生 schema 8 实体身份保持，旧服务跨修订投影按语义继承本地身份。
- 回退旧程序必须同时恢复对应旧 schema 备份；不能只替换二进制继续打开 schema 8 库。
  自定义封面图片仍不包含在数据库备份中。

先前 0.8.0 开发构建的实际 Mac 升级、真实封面和 WASAPI 播放证据保留在
[验证报告](Rust_Validation.md)与[播放调查记录](../docs/Playback_Fix_20261027.md)中。
0.8.1 的构建、产物验证与发布状态单独记录，不以旧构建证据替代本次验收。

# 0.8.0

程序 0.8.0 | API /api/v1/ | schema 7 | 快照兼容 3..=7

新增：按音效库/专辑归类（文件内嵌 Library）、侧栏音效库列表与封面缩略图、`albums` / `search --album` 命令。

# AudioLib Explorer release notes

## 0.6.5: update check and portable package fixes

Release identity: program `0.6.5` | API `/api/v1/` | schema 6 | snapshot format
`ale-s6-cld1-t3-m2-p1`. No database migration; schema and snapshot formats are unchanged.

Versions: program 0.6.5 | API /api/v1/ | schema 6 | snapshot compat 3..=6

Upgrade notes:

- 0.6.5 is a patch release compatible with 0.6.x peers (`>=0.6.0, <0.7.0`); schema and
  API are unchanged, so client and server can be upgraded independently.
- The 0.6.4 Windows portable ZIP used backslash entry names and could not be installed by
  the auto-updater; 0.6.5 packages install normally from 0.6.3 and 0.6.4.

Changes:

- Updater: an empty release list is retried and then reported as an error instead of
  "up to date"; a newer release skipped for a missing or invalid package is reported
  explicitly; successful checks are logged (#62).
- Packaging: the Windows portable ZIP is written entry by entry with `/` separators, and
  validation rejects backslash, directory, `..` and duplicate entries (#63).

## 0.6.4: preview volume dB label live refresh fix

Release identity: program `0.6.4` | API `/api/v1/` | schema 6 | snapshot format
`ale-s6-cld1-t3-m2-p1`. No database migration; schema and snapshot formats are unchanged.

Versions: program 0.6.4 | API /api/v1/ | schema 6 | snapshot compat 3..=6

Upgrade notes:

- 0.6.4 is a patch release compatible with 0.6.x peers (`>=0.6.0, <0.7.0`); schema and
  API are unchanged, so client and server can be upgraded independently.

Changes:

- Desktop: the preview volume bar's dB readout now refreshes live while dragging
  (and shows `-inf dB` at 0), with a regression test (#58).

## 0.6.3: startup auto-update, WASAPI idle release, beta release flow

Release identity: program `0.6.3` | API `/api/v1/` | schema 6 | snapshot format
`ale-s6-cld1-t3-m2-p1`. No database migration; schema and snapshot formats are unchanged.

Versions: program 0.6.3 | API /api/v1/ | schema 6 | snapshot compat 3..=6

Upgrade notes:

- 0.6.3 is compatible with 0.6.x peers (`>=0.6.0, <0.7.0`); client and server can be
  upgraded independently.

Changes:

- Desktop and server: check GitHub Releases at startup and apply updates with
  verified downloads, staged rollout and startup recovery (#53).
- Audio: the WASAPI output stream is released when preview is idle, so other
  applications and DAWs can use the device in exclusive or shared mode (#54).
- Release flow: beta tags and pre-releases, side-by-side beta install, and a scripted
  beta smoke test (`tools/beta-smoke.ps1`) (#51, #52).
- Desktop: the preview volume dB label refreshes live while dragging (#50).
- Server: waveform bundle supports `If-None-Match` (304); unauthenticated requests
  still get 401 (#49).

## 0.6.2: snapshot download and low-disk fixes, clearer client errors

Release identity: program `0.6.2` | API `/api/v1/` | schema 6 | snapshot format
`ale-s6-cld1-t3-m2-p1`. No database migration; schema and snapshot formats are unchanged.

Versions: program 0.6.2 | API /api/v1/ | schema 6 | snapshot compat 3..=6

Upgrade notes:

- 0.6.2 is compatible with 0.6.0 and 0.6.1 peers (`>=0.6.0, <0.7.0`); client and
  server can be upgraded independently.
- v0.6.1 shipped only the macOS server package; the Windows client package resumes
  with 0.6.2.

Changes:

- Server: fixed an occasional 500 on the first waveform bundle download (#43).
- Server: when disk space is low, idle snapshots of old revisions are evicted before
  the server answers 507 (#45).
- Server: `/library` now reports only the database file name, not its path (#46).
- Client: tolerates a missing `LibraryInfo.database`; clearer messages for
  `HOST_FORBIDDEN`, `ADMIN_LAN_ONLY` and 429 rate limiting (showing `Retry-After`);
  the `.local` host-name hint is shown only for 401 responses that did not come from
  the AudioLib server (#44).
- Desktop: the list-waveform worker releases its database connection when idle,
  fixing a Windows test flake (#47).

## 0.6.1: server hardening, waveform bundle cache and patch compatibility

Release identity: program `0.6.1` | API `/api/v1/` | schema 6 | snapshot format
`ale-s6-cld1-t3-m2-p1`. No database migration; schema and snapshot formats are unchanged.

Upgrade notes:

- **One full snapshot download after upgrading from 0.6.0.** Snapshot ETags changed
  from weak `W/"<library_id>-r<revision>"` to strong `"snapshot-<UUID>"`, so the
  first sync re-downloads the library once; later syncs are incremental as before.
- **Clients and server must both be 0.6.1.** The version handshake is mutual and
  0.6.0 only accepts an exactly matching 0.6.0 peer, so 0.6.0 and 0.6.1 cannot connect
  in either direction. From 0.6.1 on, patch releases of the 0.6 line accept each other
  (`>=0.6.0, <0.7.0`), so later 0.6.x upgrades need not be simultaneous.
- **`manage_mode` now defaults to `lan`** (was `all`). Without an explicit setting,
  scans and deletions are only allowed from the LAN, even with a token.
  Set `manage_mode = "all"` to keep the previous behaviour.

Changes:

- Server: new **403 `HOST_FORBIDDEN`** for tokenless LAN requests whose Host is not
  an IP, a LAN host name or a configured address (DNS-rebinding protection);
  tokenless LAN access by IP or LAN host name is still allowed.
- Server: new **429 `AUTH_RATE_LIMITED`** after 60 failed authentications from one
  IP within 60 seconds. 500/507 error messages no longer include server paths.
  Each listener accepts at most 1024 connections. Tokens must be at least 32 characters.
- Waveform bundle downloads are cached.
- Snapshot downloads abort a read that stalls for 90 seconds and resume with
  `Range`; there is no limit on total transfer time.
- Client UI review fixes; editing context is preserved.

## 0.6.0 local iteration: mirror cache management

Based on main `e90596d`; local delivery does not publish a tag or deploy a server.

- Server Settings → Cache and export adds **Open mirror folder** for the selected
  server's existing, identity-matched snapshot. It remains available during sync.
  Saved LAN/external profiles in the same group can share a known matching library.
- Startup housekeeping reclaims known stale top-level temporary files across
  cached libraries. Generated old mirrors are pruned after a successful swap.
- Cleanup uses nonblocking OS leases and preserves the opened/current mirror,
  resumable downloads, protected recovery jobs, manual backups and unknown files.
  Replaced-library cleanup no longer recursively removes arbitrary contents.

Exact local validation, package and installation identities are recorded in
[Rust validation](Rust_Validation.md).

## Unreleased: resumable remote database sync

This iteration is based on `origin/main` at `d64c0a7` (workspace version 0.6.0),
including its Waveform management, Metadata publication ordering and keyboard
audition fixes. It is a local development build; it does not replace a published
tag or deploy the production server. Older candidate sections below are history.

- Snapshot downloads retain compressed checkpoints and resume after interrupted
  connections or client restarts while continuing to decompress during transfer.
- Both sync pages expose Pause, Continue Sync and Restart Download. A deliberate
  pause persists through startup, polling and write reconciliation.
- A 30-second network stall triggers bounded retries. Exhaustion retains the
  checkpoint; authentication, corrupt data and disk errors stop automatic retries.
- Matching client/server builds use fixed snapshot IDs, strong ETags and byte
  ranges. Expired objects or a server restart safely require a fresh snapshot.
- CLI `remote sync` reuses checkpoints; `--restart` discards the current endpoint's
  transfer. Snapshot formats remain subject to the shared compatibility catalog and protected migration; schema 6 support is retained.

See [remote mode](Rust_Remote_Mode.md) for protocol, disk-space and recovery details.

## 0.6.0: Plan B storage and shared migration

Release identity: program `0.6.0` | API `/api/v1/` | schema 6 |
snapshot schema boundary 3..=6, subject to the complete format/capability catalog.
This is the main baseline for the resumable-sync iteration above. Measurements
and candidate status below describe the earlier Plan B validation; current local
delivery evidence is recorded in [Rust validation](Rust_Validation.md).

- Plan B removes six persisted derived-token columns while retaining tokenization
  revision 3, all twelve logical FTS5 columns, full positions and document lengths.
  Schema 6 uses contentless-delete storage and the pinned SQLite statistics fixes.
- Client, CLI and server share compatibility diagnosis and the owned
  inspect/plan/apply/resume/verify/rollback executor. Version differences alone do
  not authorize rebuilding a library. Unknown formats block unsafe use.
- Migration preserves stable IDs, Metadata, annotations, references, scan history
  and unknown supported extensions. The explicitly authorized retirement removes
  `play_history`, `audio_files.play_count` and `audio_files.last_played_at`.
  Original playback data remains recoverable in the complete pre-upgrade backup.
  The p1 format declares play_history_retired=2; earlier unpublished p0 is read-only
  compatible and migratable.
- Playback events live only in client-local history.db, default 5000 per library.
  Local legacy history imports after backup and before retirement; server/snapshot
  history is not imported. Cache replacement leaves this independent store intact.
- AudioFile JSON/CSV no longer contain play_count; attributes no longer append
  last_played_at. New clients ignore these extra fields in old server responses.
  Existing server playback routes keep validation and no-write behavior. Deploy
  clients before servers: old binaries require the removed JSON counter field.
- Download/decompression counters and migration phases/counts reach the UI.
  Invalid checkpoints stop resumption; process-crash recovery is tested for copy,
  indexing, publication and rollback. Cache retries preserve the previous snapshot
  and leave abandoned jobs intact for owner review.
- The CR branch incorporates released 0.5.0, retains its Waveform cache management
  and same-revision replies, and explicitly tests both 0.4.11 and 0.5.0 legacy peers.
  It rejects stale/unbound snapshots, checks UPDATE OF retirement dependencies,
  binds recovery to actual tokenizer sources and admits settings mutations through
  the same peer-catalog check. See [the CR record](api/Search_Storage_B_CR.md).
- Full-copy validation reduced the 909,342-record library by 45.572%, with complete
  rollback and search-result checks. First-use sorting still has a reproducible
  latency regression despite passing measured P95 targets; resolve its release
  acceptance before deploying this draft candidate.

See the [migration contract](api/Library_Migration_Compatibility.md),
[v6 iteration and acceptance](api/Schema_V6_Iteration.md) and
[CR validation record](api/Search_Storage_B_CR.md) for exact evidence and
remaining limits. Database timings do not substitute for the separate GUI or Mac
acceptance work recorded below.

## Previous unreleased baseline: upgrade recovery and integrated client/server

This candidate includes `origin/main` at `71bb1fd`, client integration at `c50bd27`
and server integration at `3eef19c`, followed by the upgrade and shutdown repairs.
The previously rejected `47ddd03` through `c0e8af9` builds must not be published.
That earlier baseline reported 0.4.11 during preparation; publication requires a new
shared program version and matching tag. Do not replace the published v0.4.11 tag.

- Existing writable libraries upgrade search text and FTS5 in committed batches,
  resume after interruption and retain one validated rollback backup. Local startup
  displays bilingual progress; server health reports the current phase and committed
  row count. Business endpoints remain unavailable until the offline upgrade finishes.
- Upgrade batches and graceful server shutdown check WAL truncation. Shutdown stops
  list Waveform workers, drains scans and snapshot jobs, then releases owned cached snapshots.
  Active downloads retain their files until their last reference is released.
- The latest client and server list Waveform changes are included, along with the
  current toolbar/focus fixes. ARM64 BM25 comparisons retain exact result-order checks
  while accepting the documented two-ULP numerical tolerance.
- Libraries, Metadata, annotations, scan history and preferences are preserved.
  API `/api/v1/`, schema 5 and snapshot compatibility 3..=5 remain unchanged.

Validation and build identity are recorded in [Rust validation](Rust_Validation.md).
The original Mac's performance rerun is deferred at the user's request. Search latency
has not met the complete **P95 latency <500ms for 1M+ records** acceptance criteria;
the recorded slow samples and pending full GUI matrix remain open. See
[known issues](Rust_Known_Issues.md) and [upgrade recovery](Rust_Upgrade_Recovery.md).
This preparation does not publish a GitHub Release or deploy the service on port 8790.

## Published v0.4.11

Release 0.4.11; the client, CLI and server share the same program version. Patch release on top of the published v0.4.10.

Versions: program 0.4.11 | API /api/v1/ | schema 5 | snapshot compat 3..=5

## Changelog

### Click-free seek, pause and stop

- The fade at seek, pause, stop and source-load boundaries is now an 8 ms raised-cosine envelope whose length is computed from the output device's sample rate (at least 32 frames), so both ends of the fade have zero slope.
- The previous fixed 32-frame linear ramp lasted only 0.67 ms at 48 kHz and 0.33 ms at 96 kHz; its corners produced an audible click on every seek, especially at 96 kHz.
- The audio callback still only reads atomics and preallocated state. Volume, channel routing, source positions and playback sessions are unchanged.

### Column widths stay after dragging a divider

- Dragging a column divider shortly after clicking it no longer snaps the column back to its default width on release, and the default width is no longer saved in that case.
- Only a genuine double-click, where neither click drags the divider, restores the column's default width.

### Seek loopback diagnostic

- The `seek-loopback` diagnostic example gained `--signal sine`, `--tone-hz`, `--source-rate` and `--source-channels` options, so it can exercise the resampling and multichannel paths, and it reports envelope corners (second difference) next to the test tone's own slope and curvature.

## Known issues

- The first Play after the output device is opened still uses a 5 ms linear volume ramp.

## Compatibility

API paths, the database schema and the snapshot compatibility range are unchanged, and the settings file format is unchanged. Upgrading keeps libraries, Metadata, annotations, scan history and preferences; runtime state stays in `%LOCALAPPDATA%/AudioLibExplorer/v1` or the existing explicit data directory. The Windows x64 portable package includes WASAPI and ASIO.

The Release provides the Windows x64 client portable package and Windows x64 and Linux x64 standalone server packages, each with a SHA-256 file and an allowed-field validation report.
