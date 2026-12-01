# 本地 Release 管线

`tools/release-pipeline.ps1` 用一次调用串联已有脚本，要求 PowerShell 7.3+。默认只展示计划；显式 `-Action Run` 才执行。原有构建、许可证、隐私、启动及数据安全检查保持各自职责，不在执行器中复制一套。

## 常用调用

```powershell
# 编辑期间预览；不构建、不验收、不创建运行目录。
pwsh tools/release-pipeline.ps1 -Tag v0.9.0

# 在已创建、指向当前干净 checkout 的实际发布标签上运行。
# Windows 客户端：版本/许可证预检 → ASIO 构建 → 打包 → portable 验收 → 固定安装。
pwsh tools/release-pipeline.ps1 -Action Run -Tag v0.9.0

# 原命令再次执行即续跑，成功阶段先核对输入、环境和产物再复用。
pwsh tools/release-pipeline.ps1 -Action Run -Tag v0.9.0

# 只读取短状态，不执行 Git/Cargo 或重新验收；这是上次运行的快照。
pwsh tools/release-pipeline.ps1 -Action Status -Tag v0.9.0

# 失败时只查看指定阶段的日志尾部，每个日志最多 80 行。
pwsh tools/release-pipeline.ps1 -Action Logs -Tag v0.9.0 -Stage accept -Tail 15 -MaxCharacters 6000
```

每阶段开始/结束各输出一行 JSON，长阶段每 60 秒补一行状态，最后输出阶段摘要和 `state.json` 路径。完整 stdout/stderr 分开落盘，每次尝试保留独立日志和收据，续跑不覆盖原失败证据；根目录日志是便于下游阶段读取的最新副本。不要把整个日志、安装文件清单或历史验证报告读进对话。使用工具运行长管线后，等待同一会话的增量结果，通常每次等待 30–60 秒；无需对每个子命令再发工具调用。

记录默认位于 `.rust-validation/release-pipeline/<tag>/<plan-name>/`，属于私有、本机生成证据，不得作为 Release 资产。`Status` 不重新证明当前输入有效；只有 `Run` 才执行复用判定。日志查看同时限制行数和 stdout/stderr 的合计字符数，单行巨型 JSON 也不会整段进入工具输出。失败保留日志、当前阶段状态和其他有效的成功收据；失败阶段自身的旧收据失效，不继续后续阶段。进程中断后同样通过 `Run` 重试。运行目录和子阶段各有独占锁；父执行器中断但构建/安装子进程仍在运行时，重试会被拒绝，等待子进程退出后再续跑，不强制终止它。

## 本地快速验收

仅在明确要求本地试用或安装交付时使用 `windows-local` 计划。它沿用现有执行器：许可证预检 → 增量 release 构建 → portable 目录打包 → 一次完整 portable 验收 → 固定安装。省略本地安装不需要的 ZIP 压缩、归档哈希和 ZIP 检查；EXE 身份、许可证、隐私、旧更新器兼容边界及启动验收仍保留。

```powershell
# 干净且已提交的 checkout；vX.Y.Z 必须对应 Cargo.toml 的版本。
# 此计划的 -Tag 只用于包版本和运行目录，不要求或创建 Git 标签。
pwsh tools/release-pipeline.ps1 -PlanFile tools/release-plans/windows-local.json -Tag v1.0.0
pwsh tools/release-pipeline.ps1 -PlanFile tools/release-plans/windows-local.json -Tag v1.0.0 -Action Run
# 失败后用同一 Run 续跑；Status/Logs 也需保持同一 PlanFile、Tag。
pwsh tools/release-pipeline.ps1 -PlanFile tools/release-plans/windows-local.json -Tag v1.0.0 -Action Status
```

已有仍有效的源码检查无需再加入；还需执行时通过 `-ChecksFile` 选择实际影响范围，未选择记为 `not-requested`。Windows 默认使用本机 `%LOCALAPPDATA%/AudioLibExplorerBuild/<checkout-hash>/target`，显式 `CARGO_TARGET_DIR` 优先；构建、打包、验收使用同一解析结果和 ASIO 配置。成功交付后自动统一清理编译中间文件，保留 release EXE 和已验收包；本次全部构建收据复用且清理已有通过收据时不重复扫描。清除依赖缓存会使下一次实际编译变慢，需要连跑多轮时可暂用 `-CleanBuildArtifacts:$false`。无需为了试用增加版本提交或创建标签。

尚未提交的试用源码无法使用有干净身份要求的管线；可以按顺序单独调用 `check-release-licenses.ps1 -Profile WindowsClient`、`build-release.ps1`、`package-portable.ps1 -SkipBuild -SkipArchive`、`validate-portable.ps1 -BinaryDirectory dist/latest/portable`、`install-local-release.ps1`，每步成功才进入下一步。无 ASIO 时前四步都加 `-WithoutAsio`。检查对应最新源码，只复用输入仍一致的结果；不要使用旧 EXE，也不要为源码草稿伪造已提交身份。

`-SkipArchive` 仍生成两份 EXE 的校验 sidecar；它会移除 `dist/latest/` 下上一份 latest ZIP 及其 `.sha256`，避免旧归档被误认为当前产物。此时只交付已验证的目录，不能声称生成了可发布归档。需要分享 ZIP 或正式发布时用普通 `windows-client` 计划；该计划仍要求真实标签并生成归档。两种计划共用构建、打包和安装目录，必须串行执行。

打包器已有的 `-PackageId build-YYYYMMDD-HHMMSS-xxxxxxxx` 使用独立 `dist/builds/<id>/`，拒绝覆盖同名产物；该模式支持 `-NoArchive` 或 `-SkipArchive`，不会替换或清理 `dist/latest/`。原 `-NoArchive` 仍要求 `PackageId`；`windows-local` 使用不带 `PackageId` 的 `-SkipArchive` 更新 latest 目录。命名目录只用于保存打包产物，固定工作安装仍为 `local_release/`。

安装器仅复制哈希不同的文件，继续核对所有包内文件、CLI 版本及一次隔离桌面启动，不重复完整 portable 套件。相同源码/环境/产物的 Run 会复用成功阶段；验收或安装失败时保留已通过的构建/打包证据。源码、feature、工具链或产物变化仍使对应结果失效。

## 选择范围与配置

| 计划 | 平台与职责 |
| --- | --- |
| `tools/release-plans/windows-client.json` | Windows x64 客户端，默认 ASIO，包含固定 `local_release/` 安装 |
| `tools/release-plans/windows-local.json` | Windows 本地快速试用，不要求 Git 标签、不生成 ZIP，保留 portable 验收和固定安装 |
| `tools/release-plans/server.json` | Windows x64 无播放服务端，显式构建验收 fixture 所需 benchmark |
| `tools/release-plans/server-unix.json` | 对应本机 Linux/macOS 服务端，同次 release 构建私有验收 helper |
| `tools/release-plans/macos-release.json` | Apple Silicon 正式发布，客户端原生验收后进入服务端，最后集中做 8 GiB 缓存维护 |
| `tools/release-plans/macos-client.json` | Apple Silicon Mac 客户端，结构与原生验收合并运行；需要已登录桌面 |
| `tools/release-plans/macos-client-beta.json` | Apple Silicon Mac 客户端 Beta 预编译，复用正式编译入口并保留中间缓存 |
| `tools/release-plans/release-assets.json` | 只读获取已发布资产元数据，核对精确资产集合和本地归档 SHA256；使用已有 GitHub 凭据 |

Windows 客户端计划按打包器的实际常规输出记录 `dist/latest/AudioLibExplorer-latest-win-x64-portable.zip` 及其 `.sha256`；`-Tag` 写入包的版本身份，不改变这两个本地文件名。

### 固定安装目录与版本来源

两个 Windows 客户端计划（`windows-client` / `windows-local`）都声明 `InstallDestination` 和 `VersionManifest` 两个变量，默认分别为当前源码根的 `local_release/` 与 `Cargo.toml`。隔离 worktree 试用或发布时，用 `-VariablesFile` 指向私有 JSON，将安装目录设为原仓库的固定 `local_release/`，版本来源仍绑定最终交付源码的 manifest；不再复制或改写安装器：

```json
{
  "InstallDestination": "<原仓库绝对路径>/local_release",
  "VersionManifest": "<最终发布源码绝对路径>/Cargo.toml"
}
```

单独安装已验收 payload 时，正式入口为：

```powershell
pwsh tools/install-local-release.ps1 -Source $acceptedPayload -Destination $fixedInstallation -VersionManifest $releaseManifest
```

三个变量须先绑定实际绝对路径。`Destination` 必须以 `local_release` 为目录名，父目录须为 AudioLib 工作区；该工作区自己的程序版本可以较旧。`VersionManifest` 单独选择 `[workspace.package]` 版本来源，路径及 SHA256 写入安装收据。安装器在关闭应用或复制文件前检查目录、manifest、链接、重叠、包白名单及版本，不修改原工作区的 Cargo 文件。

安装锁和证据位于安装目录父工作区的 `.rust-validation/`，不同源码 checkout 指向同一固定安装时共享排他锁。计划把所选 manifest 声明为安装阶段的 `input_files`、固定安装声明为输出。只更改安装路径或 manifest 身份会重新验证安装，不使仍有效的 build/package/accept 收据失效；实际源码、工具链或打包输入改变仍按原管线规则失效。

原生构建计划在 release 构建前执行 `license-preflight`，复用 `dependency-licenses.ps1` 的选定依赖图与 notice 解析，检查实际 target、roots、features 及固定材料身份。此阶段只使用 locked/offline Cargo 元数据，不编译、不下载、不生成包。它每次 Run 都重新检查外部依赖缓存中的材料；输入不变时收据身份稳定，不使后面的成功构建失效。打包与验收仍执行原有许可证检查，ASIO SDK 等额外材料仍由原准备/打包流程验证。离线缓存不完整时先准备依赖，不通过一次试编译发现缺件。`-ChecksFile` 的源码检查在版本预检之后插入，没有版本预检的计划则插入最前面；若本轮还需执行耗时源码检查，在前期环境核对时先单独运行下面的轻量许可证预检。

候选构建若不经过标签管线，也应先调用同一预检入口；服务端通过不能替代客户端闭包通过：

```powershell
pwsh tools/check-release-licenses.ps1 -Profile WindowsClient
pwsh tools/check-release-licenses.ps1 -Profile WindowsClient -WithoutAsio
pwsh tools/check-release-licenses.ps1 -Profile MacosClient
pwsh tools/check-release-licenses.ps1 -Profile Server -Target aarch64-apple-darwin
```

预检在相应构建主机上执行；Mac/Linux 的闭包和后续原生验收仍需匹配主机，不将 Windows 合成路由测试描述为原生通过。

其他计划通过 `-PlanFile` 选择。用 `-VariablesFile <private.json>` 覆盖该计划声明的变量；保留变量 `Tag`、`Commit`、`Root`、`RunDirectory`、`TargetDirectory`、`Asio` 不允许覆盖。`Asio` 由 `WithoutAsio` 自动派生，未声明 `WithoutAsio` 的计划为 false。例如 Windows 无 ASIO 配置为 `{"WithoutAsio":true}`，对应的 build/package/accept 和示例源码检查会同时改变；不追加另一套矩阵。Linux arm64 服务端为 `{"Target":"aarch64-unknown-linux-gnu","Suffix":"linux-arm64"}`，Mac 服务端为 `{"Target":"aarch64-apple-darwin","Suffix":"macos-arm64"}`，必须在匹配主机运行；仿真执行仍须明确记录。不同平台/特性使用独立运行目录。

源码检查按实际改动选择，不因为管线名称包含 release 就全量重跑。将选好的阶段写入私有 `checks.json`，通过 `-ChecksFile` 前置执行；`tools/release-plans/checks.example.json` 仅示范受影响 Windows 客户端的单次 ASIO 检查。不要直接把示例当每次发布的必选清单。专项数据安全回归可作为额外阶段调用原脚本，参数与原入口一致。未传 `-ChecksFile` 时摘要明确记录 `source_checks=not-requested`，不宣称功能测试通过；已在别处完成的验证保留原身份，按 Testing Strategy 判断有效性。

稳定且未受影响模块按 [回归精简规则](Testing_Strategy.md#稳定模块的回归精简) 省略检查阶段，已有阶段可继续使用 `reuse: inputs`。单个搜索集成测试的阶段参数可用 `{"Package":["audiolib-db"],"Test":"search_fragments"}`；桌面模块可用 `{"Package":["audiolib-desktop"],"Bin":"AudioLibExplorer","TestFilter":"controller::search_tasks::tests::","Asio":"${Asio}"}`。选中测试缩小执行范围，`input_paths` 仍须覆盖其实现、消费者契约、依赖和测试输入，不能只留测试文件来强行复用。`check-local.ps1` 不再隐式检查 workspace，旧私有阶段若未选包需补 `Package` 或明确的 `Workspace: true`。这不改变新 payload 的构建、包验收和固定安装要求。

```powershell
pwsh tools/release-pipeline.ps1 -Action Run -Tag v0.9.0 -ChecksFile .rust-validation/checks.json
pwsh tools/release-pipeline.ps1 -Action Run -Tag v0.9.0 -PlanFile tools/release-plans/server.json
pwsh tools/release-pipeline.ps1 -Action Run -Tag v0.9.0 -PlanFile tools/release-plans/server-unix.json -VariablesFile .rust-validation/linux-arm64.json
pwsh tools/release-pipeline.ps1 -Action Run -Tag v0.9.0 -PlanFile tools/release-plans/macos-release.json
```

Mac 构建失败的原始证明保留为独立 attempt 文件；成功后才更新供打包使用的证明。Mac 正式归档不可覆盖：已成功归档后来失效时，选择新的运行目录重新交付，不删除旧验收证据。Windows 安装器先核对完整包白名单、版本和所有目标路径，再关闭应用和复制文件；安装过程有独占锁，拒绝重叠来源路径。它缓存已经确认过的目录祖先检查，跳过内容相同的文件，仍核对所有包文件 SHA256、CLI 版本和一次隔离启动。锁定文件或未排空的实例使安装失败，不强杀进程，不清空安装目录和工作数据。相同安装产物的有效管线收据可直接复用。

## 复用与扩展

计划是可信的可执行配置，不能运行来自不受信来源的计划。每个阶段指定唯一 `id`、`script` + 类型化 `parameters`，或原生命令 `command` + `arguments`。参数通过 JSON 传给独立 PowerShell 子进程，不拼接 shell 命令；布尔值和数组保留类型。变量使用 `${Name}`，完整变量值可为布尔或数组。`needs` 只能引用之前的阶段。

GitHub 阶段可声明 `github_auth: true`：依次使用已有 token 环境、`gh` 缓存凭据、Git Credential Manager 的非交互凭据。token 只进入该阶段子进程的环境，不写入参数、状态或父环境，也无需每次工具调用重新拼接认证代码。没有凭据时失败，不弹出登录流程。

- 默认按确切源码提交复用，适合构建、打包、实际 payload 验收。最终 main/tag 身份变了就重新生成实际交付物。
- `reuse: inputs` 适合源码功能检查，必须显式声明 `input_paths`；使用 Git 对象清单验证相关输入，不重新读取或哈希整套源码。文档提交可保留未变源码检查，但不能让不完整的路径列表掩盖真正改动。
- `input_files` 对 Git 外的原生包、验收报告或其他文件/目录计算身份；`outputs` 声明必须存在且匹配 SHA256 的产物。目录包含完整相对文件集合，并拒绝链接；Unix 同时核对文件权限模式。
- `needs` 引用的已验收产物保持只读；每次实际阶段执行后重新核对依赖身份，修改它们会使当前阶段失败并阻断安装。需要变换产物时写入本阶段的独立输出。复用前和最终汇总前同样重新确认 checkout/标签身份。
- 源码、执行器、命令脚本、参数、依赖收据、工具版本或已声明环境变化，都会使相关阶段失效。标准的目标编译器参数、Cargo target/profile、SDK 和链接环境自动计入身份；工具版本在仓库目录中查询，匹配实际 Rust 工具链选择。外部 SDK/工具文件变化时也应使用新运行目录；额外相关环境键可放入 `environment_variables`，工具版本放入 `environment_tools`。
- `reuse: never` 用于必须重新读取的在线状态或外部可变材料（如 registry notice）。状态、日志、命令参数文件均私有；token、密码和服务器地址通过本机环境提供，不写入计划或发布记录。

服务端计划在 `accept` 阶段把原生验收 JSON 写到 `${RunDirectory}/server-validation.json`，并将文件声明为阶段产物。读取收据前确认对应运行的 `accept` 状态为 `passed` 或 `reused`。独立调用 `validate-server-package.ps1` 时可用 `-ReportPath` 选择工作区 `.rust-validation/` 下的 `server-validation.json`，原有 stdout JSON 仍可用。Unix 原生计划在同一条 release Cargo 命令中构建私有的 search-benchmark，验收阶段直接用它生成两个独立的合成资料库。helper 由构建收据核验，仅用于本机验收。独立的 Unix 验收仍可由 Cargo 生成夹具。

Docker 继续通过 `package-server-docker.ps1` / `validate-server-docker.ps1` 消费已验收的 Linux 包。其本机路径与 fixture 需明确选择，可按上面的阶段格式放进私有计划；不要把 Docker 验收与原生包验收互相替代。不同本机平台各调用一条计划，执行器不假设 SSH 主机、生产配置或共享容器。

## 多平台协调与失败恢复

先固定本次请求的 payload 范围及候选，beta 门禁通过后再冻结最终 main/tag 身份。用简短表格记录每份 payload 的 target、features、主机、运行目录、原有证据和剩余门禁；现有管线状态继续承担阶段记录，无需每轮重写 `.rust-validation` 中的历史编排器。

- Windows、Mac、Linux 在独立构建/输出目录上并行；共用 Cargo target 或同一个 `dist/latest` 子树的任务顺序执行。Mac 客户端和服务端同样需要避免共享 target 上的编译争用。
- Linux x64/arm64 共用 `server-unix.json` 的 `unix-server` 计划名。两者显式使用不同 `-RunDirectory`，并核对 Target/Suffix、构建缓存及输出隔离，不能只换 VariablesFile 后沿用默认运行目录。
- 某架构 Linux 包验收通过即可启动该架构 Docker，无需等待其他平台。Docker 导出/压缩失败可使用已有 `-ExistingImageId sha256:...` 恢复；入口仍会检查原生包和镜像内二进制身份。
- 同一 Run 负责判断哪些收据可复用。打包失败时保留构建，验收驱动失败时保留实际 payload；输入变化导致管线判定失效时按其结果执行，不删除状态或手写通过收据。新预检改变了计划身份，首次使用新版计划时已有旧收据可能失效，不承诺跨这次工具更新复用历史构建。
- 大 Docker 归档优先从持有已验收文件、网络可用且已有授权凭据的主机上传，避免经另一台电脑中转 NAS 大文件。两种架构各自验收后，协调器按各架构的就绪信号启动上传，遇到可恢复故障时回查同一草稿并单路补传。[Docker 草稿上传协调器](#docker-草稿上传协调器)
- 发布完成后的说明/验收记录更新不触发重建。保留实际源码和二进制身份；同版本替换仅限明确授权的 payload，不能移动 tag，也不能顺带重建、上传其余包。普通标签计划要求 tag 与 checkout 相同；替换使用明确的独立流程和真实来源证明，不能伪造标签身份。例见 [0.9.3 客户端替换记录](Rust_Release_0.9.3.md)。

发布后如果固定安装已与正式 payload 全文件哈希一致，按 AGENTS.md 完成发布身份和安装核对即可；不因“已发布”再跑一遍完整 portable 套件。生产服务更新另按请求授权和部署契约执行。

## 近期交付复盘（2026-11-09）

本轮对照了“将 beta 合并到 main 并发布小版本”“整理 beta 分支并启动下个版本发布”“同步 beta 并准备下一版本发布”“排查预览播放指针残留与破音”“精简开发与发布测试流程”的消息与命令记录，以及仓库 0.8.7、0.9.0–0.9.3 发布记录。聊天总时长包含审查、修复、等待和上传，不等于打包耗时；以下只列有阶段证据的事件。

| 事件 | 效率结论与处理 |
| --- | --- |
| 0.9.3 Mac 客户端 build 成功耗时 533.4 秒，随后 package-accept 在 3.76 秒因 `block2@0.5.1` notice 缺失失败；补查实际闭包为 492 项，10 项缺件 | 新增构建前精确闭包预检。0.9.0 的 Mac server 材料已补齐，仍未覆盖此 client 闭包；不能以另一种产品的预检替代。私有原始证明：`.rust-validation/release-093/mac-candidate/native-package-failure-inspection.stdout.json`、`native-selected-license-preflight.stdout.json`。 |
| 只读远端核对时，[v0.9.1](https://github.com/Freedragonlancer/AudioLib-Explorer/releases/tag/v0.9.1) 和 [v0.9.2](https://github.com/Freedragonlancer/AudioLib-Explorer/releases/tag/v0.9.2) 均各有 Windows client、Mac server 两归档及两份 SHA256，未达到当前完整发布的七归档集合；本机未找到这两版的阶段验收收据 | 不以“已发布”推导全平台交付或验收通过，也不把少发平台当默认提速手段。审查按当次实际资产和授权范围记录，缺少耗时证据则保持未取证，不补建旧版本。 |
| 0.9.3 Windows server 包装失败后保留 956.0 秒 build，仅续 package 103.5 秒、fixture helper 107.8 秒和 accept 20.3 秒 | 保留这个已奏效的续跑方式，不新增执行器。私有证据：`.rust-validation/release-093/windows-server-final-delivery.json`。 |
| 0.8.6 Docker wrapper 修正 SHA256 大小写比较后，复用同一 arm64 归档；该次聊天还记录了大文件跨主机上传长时间等待 | 先区分报告/传输失败和制品失败；保持归档字节，选用直接上传路径。私有恢复证据：`.rust-validation/release-086/docker-recovery/delivery-summary.json`。 |
| 0.8.7 beta 首次 root 读取超时，身份和配置确认后通过只读阶段续验；后续验收驱动修改未重建七份 payload | 保留失败历史与原身份，仅补受影响门禁，不为工具/文档修正自动重启服务或重建整版。见 [原始记录](Rust_Release_0.8.7.md#beta-两端验收与阶段续跑)。 |
| 0.9.3 明确授权的两种客户端替换保留其余五份 server/Docker 归档与 tag | 已有正确范围控制，写入 release skill；它是授权例外，不能推广为默认同版本覆盖。见 [发布记录](Rust_Release_0.9.3.md)。 |

本次验证为脚本合成测试、计划预览和文档检查，不声明端到端 release 提速实测。当时发现独立 Unix 验收会通过 Cargo 另行生成 debug 夹具。原生计划已将 helper 纳入同一 release 构建。

## 发布、缓存和工具验证

管线不创建标签、提 PR 或自动发布 Release。发布仍使用已授权的 `release-create.sh` 入口；发布后可选用 `release-assets.json` 合并元数据/集合/摘要检查。该只读计划核对所提供的本地归档，不替代首次从 GitHub 下载后的内容复核。发布后固定安装与正式产物身份同步仍按 AGENTS.md 执行，不把本地构建的相同版本号当作同一发布二进制。

发布助手支持显式 `--draft` 创建未发布草稿，例如 `tools/release-create.sh <tag> --draft --notes-file <reviewed-notes>`。草稿总是带 `--latest=false`；beta/rc 草稿仍保留预发布标记。省略 `--draft` 时，原正式版与 beta/rc 发布规则不变。创建模式的 `--dry-run` 只打印命令。实际创建前通过已认证的 Release 列表检查同标签草稿或正式 Release。字面资产名若以 `-` 开头，放在 `--` 后，助手会保留下游参数边界。GitHub CLI 带资产的创建分多次请求执行，分批上传时先创建空草稿。[GitHub CLI 创建 Release](https://cli.github.com/manual/gh_release_create)

### 草稿续传与显式发布

`--resume-draft` 处理已存在的同标签草稿，默认保留草稿状态。发布权限来自当前任务。原生包和 Docker 包统一进入同一个上传协调器。所有操作在核对过的发布 checkout 中执行，各主机使用相同的目标 GitHub 仓库、冻结标签与审定 notes 文件。可用任务内的 `GH_REPO` 显式固定目标仓库。[GitHub CLI 环境变量](https://cli.github.com/manual/gh_help_environment)

#### 同一草稿的上传协调器

首次上传前先创建一次空草稿。已有草稿时直接查询。通过已认证的 Release 列表确认同标签记录唯一、`draft=true`，将数字 ID 记为 `draft_id`。保留同一份审定 notes，供协调器与最终发布使用。

```bash
# 草稿尚未创建时执行以下一行。
tools/release-create.sh "$tag" --draft --notes-file "$notes"
gh api --hostname github.com --paginate 'repos/{owner}/{repo}/releases?per_page=100' \
  --jq ".[] | select(.tag_name == \"$tag\") | [.id, .draft] | @tsv"
```

每份原生包或 Docker 镜像通过验收后，将原归档和 `.sha256` 放入上传主机的 `accepted_assets` 目录。确认交接文件完整后，在 `ready` 目录原子提交对应的 `<archive>.ready.json`。先把 JSON 写到该目录的临时文件，关闭后再改名为最终文件名。收据的 `tag` 填冻结标签，`commit` 填发布 checkout 的完整 HEAD，`archive` 填归档 basename，`sha256` 填归档的 SHA256（64 个十六进制字符），可选 `ready_utc` 记录 UTC 就绪时间。各文件对可以独立到达。发布期间保留交付文件与收据的原始内容。

在能直接读取交接文件的主机上，从冻结标签对应的 checkout 启动一次协调器。`-AllPairs` 按该标签的资产约定等待所有文件对。首轮合计最多两路，有空位时可先上传已就绪的原生包，等待队列中优先派发已就绪的 Docker 包。两个 Docker 架构都可首轮并行。用 `-Bash` 显式选择 Bash，或用 `-WaitSeconds` 调整就绪等待时长。

```bash
pwsh -NoProfile -File tools/release-stage-docker.ps1 \
  -Tag "$tag" -DraftId "$draft_id" -NotesFile "$notes" \
  -AssetDirectory "$accepted_assets" -ReadyDirectory "$ready" -AllPairs
```

同一草稿的所有文件对由同一主机、同一 checkout 上的协调器派发。草稿上已有独立上传时，等其结束后再启动协调器。旧工作流可沿用省略 `-AllPairs` 的 Docker 专用模式。

遇到可恢复的传输失败，协调器暂停派发，等待在途的原生包和 Docker 包上传全部退出，再只读核对同一草稿及其 tag、审定正文与资产身份。若 POST 报错后 GitHub 已收到文件，`uploaded` 状态、大小和 SHA256 全部匹配即可确认成功。确认缺项后，同一队列转为单路，使用原文件补传缺少的归档或校验文件。发现 `starter`、缺少可信摘要或身份冲突时暂停，保留现有远端资产。需要继续时先查明原进程与远端状态，再用原参数重跑。协调器把单路模式与尝试记录保存在私有目录 `.rust-validation/release-upload/<tag>/<id>`，重跑沿用同一草稿的恢复状态。[GitHub Release 资产上传](https://docs.github.com/en/rest/releases/assets#upload-a-release-asset)

#### 手工恢复单个文件对

需要手工检查或补传单个文件对时，先确认该草稿的协调器和已有上传均已退出。独立入口一次接收一个已验收的文件对。现有资产的名称、状态、大小和 SHA256 均匹配时跳过。

```bash
tools/release-create.sh "$tag" --resume-draft --stage-independent --draft-id "$draft_id" --timings \
  --notes-file "$notes" -- "$archive" "$archive.sha256"
```

#### 上传分段计时

`--timings` 在计时启动后随独立上传者退出输出一行带 `RELEASE_UPLOAD_TIMING ` 前缀的 JSON，单位为毫秒。保留每个上传者已有的独立日志。计时属于单个任务，并行窗口另外用任务的起止时间衡量。

| 字段 | 计时范围 |
| --- | --- |
| `read_hash_ms` | 本地读取、文件大小和 SHA256 校验，包括上传前后原有的复核。若调用方传入复制与复验耗时，此值包含两部分。 |
| `post_ms` | 归档与校验文件 POST 的合计，可通过 `post_archive_ms` 和 `post_checksum_ms` 分别查看。包括流式读取、网络传输及 GitHub 响应。 |
| `remote_verify_ms` | 已有草稿发现、标签和资产元数据复核请求的合计。 |
| `post_attempts`、`post_failures`、`exit_code` | POST 尝试次数、命令报错次数和整个校验任务的结果。远端已经接收的文件可以在 POST 报错后核验成功。 |
| `failed_post_asset` | 末次失败且尚未核验成功的 POST 资产名。否则为空。协调器只用该资产的上传连接错误触发恢复。 |

协调器保留原生包和 Docker 包每次上传的分段计时。生产端把包交接到上传目录的复制和复验属于就绪前阶段。人工调用独立入口时，若已测量上传主机入盘复制和 SHA256 复验，可用 `--timings --intake-read-hash-ms <整数毫秒>` 传入实测值。收据分别保留 `intake_read_hash_ms` 和 `local_read_hash_ms`。重试复用已核验的本地副本时省略入盘计时参数。只补传校验文件时，`post_archive_ms` 为 0，远端已有完整文件对时 `post_ms` 为 0。

#### 完整核验并显式发布

协调者确认上传协调器已退出且全部文件对通过核验，再从拥有完整本地资产集的 checkout 执行显式发布。`all_assets` 包含合同要求的全部归档与 `.sha256` 路径。`--publish-staged` 核验完整资产集的名称、`uploaded` 状态、大小及 SHA256，按草稿 ID 更新发布状态，然后复核正式 Release。缺项、未完成状态或摘要冲突会阻止发布。如果发布请求结果不明，按同一个数字 ID 进行只读核验，再决定是否继续。

```bash
tools/release-create.sh "$tag" --resume-draft --publish-staged --draft-id "$draft_id" \
  --notes-file "$notes" -- "${all_assets[@]}"
```

#### 单上传者累计上传

冻结正式标签和发布正文后，创建一次草稿。每份正式包通过对应平台验收后，把归档和 `.sha256` 加到同一上传者保留的路径数组 `staged_assets` 中。数组包含本批及之前各批的全部文件，使脚本能核对草稿上的每个已有资产。

```bash
# 创建空草稿，后续各批使用同一 tag 和原审定正文。
tools/release-create.sh "$tag" --draft --notes-file "$notes"
staged_assets=()

# 每份包验收通过后累积其路径。预览查询草稿，且不会上传。
staged_assets+=("$archive" "$archive.sha256")
tools/release-create.sh "$tag" --resume-draft --stage-pairs --dry-run --notes-file "$notes" -- "${staged_assets[@]}"
tools/release-create.sh "$tag" --resume-draft --stage-pairs --notes-file "$notes" -- "${staged_assets[@]}"

# 资产齐全后，核验完整集合并显式发布。
tools/release-create.sh "$tag" --resume-draft --publish --notes-file "$notes" -- "${staged_assets[@]}"
```

`--stage-pairs` 仅处理草稿。每次输入都要包含完整的归档与 SHA256 文件对。若已上传其中一件后传输失败，待原进程结束，用同一组文件重跑该批，已匹配的文件会跳过。草稿出现状态不完整的资产记录或摘要冲突时，脚本停止，先检查原上传状态。单上传者的 `--publish` 必须与 `--resume-draft` 同用，按完整集合补齐缺项并核验后发布。

续传使用 `gh` 的只读 JSON 查询、原生 SHA256 工具和 PowerShell 7 的离线资产合同，不增加 Python 或独立 jq 依赖。合同清单来自唯一入口：

```powershell
pwsh tools/verify-release-assets.ps1 -Tag v0.9.6 -ListExpectedAssets
```

清单离线逐行返回归档及 `.sha256` 的精确文件名。普通续传与正式发布要求合同完整集合，分批续传使用合同中的完整文件对。额外项、重名、既有正式 Release、源码 tag object、标题、预发布标记或审定正文不一致均拒绝。待续传资产的名称、状态、大小和服务器 SHA256 全部匹配时才跳过。发布前再次读取并核验完整资产集。

这些检查不替代原生 payload 验收。恢复后的正式 Release 仍需做线上元数据/摘要核验和固定安装同步；同版本资产替换仍须单独授权。

包含 Rust 构建/检查的计划默认在全部交付阶段成功后追加 `Intermediate` 清理，`-BuildCacheLimitGiB` 默认 0（清除全部合格中间文件），可显式设为正数按预算保留。管线先释放构建租约，再独占清理；子检查/构建自动延后清理，不在 ChecksFile 中再加一次。清理保留 profile 根目录的最终 EXE/库/PDB，不破坏 build/package/accept/install 身份或续跑；全部构建阶段复用时复用上次成功清理，显式 `-CleanBuildArtifacts` 可要求重新维护。交付失败不清理，清理失败保留已通过的交付收据供续跑。只读资产核验计划不自动创建或清理缓存。SDK、正式包和固定安装均保留，详见[编译缓存维护](https://github.com/Freedragonlancer/AudioLib-Explorer/blob/main/doc/Rust_Build_Cache.md)。

Windows 和 macOS 可各保留一个专用发布 checkout、一个已登记的 `CARGO_TARGET_DIR` 和一个正数缓存预算。Beta 候选和正式标签在同一个 checkout 路径使用自己的 Git 提交，正式产物仍由正式标签的管线生成。每个版本的 `RunDirectory` 单独保留。路径、工具链和 feature 选择固定后，Cargo 可以复用仍匹配的依赖和编译结果。

同一 target 上依次完成客户端和服务端交付。Mac 正式发布使用 `macos-release.json`，由计划在最后统一维护 8 GiB 缓存。Windows 分开运行客户端和服务端时，前一个计划传 `-CleanBuildArtifacts:$false`，该 target 的最后一个计划指定 `-BuildCacheLimitGiB 8`。8 GiB 是两端的起始预算，可根据实际收据和可用磁盘空间调整。独立源码检查目录按开发检查的缓存规则管理。

多份计划共享同一受管缓存时，等它们的构建与交付全部结束，再集中维护一次；不要给每条并行计划都追加清理。只复用原有结果、未构建/测试 Rust 的文档或流程任务不触发维护扫描。

### macOS Beta 客户端预编译

Mac 发布前需要补跑的本机 Debug 源码检查，先在冻结的发布 checkout 中以 `-SeparateDebugTarget` 单独运行。该选项从同一配置的发布 target 派生独立的 `-debug` 目录，检查后的清理也作用于该目录。最后一个正式打包计划继续用 `-BuildCacheLimitGiB 8` 维护发布 target。下面以资料库管理回归为例。

```bash
pwsh -NoProfile -File tools/check-local.ps1 -Package audiolib-db \
  -Test library_management -Stage Tests -Target aarch64-apple-darwin -SeparateDebugTarget
```

冻结候选后，在固定 Mac 发布 checkout 校验 HEAD 和工作区状态，沿用正式版的 `CARGO_TARGET_DIR`、Rust 工具链、SDK 与编译参数。同一个 target 上先完成 Mac Beta 服务端的构建和验收，再趁 Windows Beta 验收运行客户端预编译。在这个阶段，`$tag` 取工作区版本，尚未创建 Git 标签。两个命令都传入关闭中间产物清理的参数。

```bash
pwsh -NoProfile -File tools/release-pipeline.ps1 \
  -PlanFile tools/release-plans/macos-client-beta.json -Tag "$tag" \
  '-CleanBuildArtifacts:$false'
pwsh -NoProfile -File tools/release-pipeline.ps1 \
  -PlanFile tools/release-plans/macos-client-beta.json -Tag "$tag" \
  '-CleanBuildArtifacts:$false' -Action Run
```

候选计划执行版本预检、本机客户端依赖许可证预检和原生构建，收据在 `.rust-validation/release-pipeline/<tag>/macos-client-beta/build.json`。

### macOS 正式发布顺序

在同一发布 checkout 切到正式标签后，以 `macos-release.json` 预览并开始正式交付。运行时需要已登录的 Mac 桌面。共享 target 先用于客户端，从正式标签执行构建、签名打包和原生验收。客户端验收通过后才进入服务端的许可证预检、构建、打包及验收。两份正式包均通过后，管线统一执行一次 8 GiB 缓存维护。

```bash
pwsh -NoProfile -File tools/release-pipeline.ps1 \
  -PlanFile tools/release-plans/macos-release.json -Tag "$tag"
pwsh -NoProfile -File tools/release-pipeline.ps1 \
  -PlanFile tools/release-plans/macos-release.json -Tag "$tag" -Action Run
```

正式客户端构建在 Cargo 调用期间启用 `cargo::core::compiler::fingerprint=info`。`build.json` 的 `build_log` 字段指向当次私有日志，各次尝试的日志单独保留。Git tree、编译参数和环境一致时，Cargo 可复用已有的 Beta 编译产物。服务端失败时用原命令和运行目录续跑，仍有效的客户端验收可复用，缓存维护等两份包均通过后再执行。

### Linux AMD64 持久发布缓存

AMD64 单独持有一个已登记的 `CARGO_TARGET_DIR`，供连续版本使用。容器内将既有 Cargo registry 卷固定挂载到 `/cache/audiolib-cargo`，并沿用固定镜像 ID、容器用户、主机名（例如 `audiolib-release-linux-amd64`）、源码路径（例如 `/work/source`）、HOME 和 target 卷挂载点（例如 `/cache/audiolib-linux-amd64`）。初始化新专用卷时确保既有构建用户可写。Cargo registry、Rustup、ARM64 输出和应用数据使用各自目录。

入口选用专用卷下的 `target-linux-amd64`，首次登记空目标后沿用同一卷。Plan 和 Run 都在固定发布 checkout 中探测 Rust 工具链，支持从其他目录用绝对路径调用入口。Run 以固定主机和 checkout 身份核对登记，并串行访问同一个持久卷。即使父进程中断，仍在运行的子阶段也会持有共享卷锁，另一标签须等该子阶段退出后才能进入。默认的 `-BuildCacheLimitGiB 8` 可按逻辑预算调整，作用于原有 `server-unix.json` 的成功后缓存维护；各标签使用独立的 `.rust-validation/release-pipeline/<tag>/linux-x64-server` 收据。运行 Docker 前继续消费该次原生服务端验收 JSON。

Plan 和 Run 都在启动原生发布计划前，使用 `-BaselineReceipt` 对照上一轮通过验收的 `amd64-build-inputs.json`。检查包括镜像 ID、实际 Rust/Cargo 工具链、`CARGO_HOME`、构建器设置的 Rust 参数和目标 `CXXFLAGS`，含各自的 remap 顺序。AMD64 入口先拒绝环境变量和 Cargo 配置中的编译器与 wrapper 覆盖，配置检查由 Cargo 读取工作区、父目录、`CARGO_HOME` 和 include。随后探测 `rustup which rustc` 解析出的绝对路径，所有发布阶段子进程使用该路径，并显式关闭两个 wrapper。输入漂移会在编译前停止。

Run 的私有构建日志逐项记录 `Fresh` 和 `Compiling`，验收通过后在当前标签的运行目录保存编译器路径、wrapper 状态及其他输入，供下一轮预检使用。旧收据可用来核对已记录的工具链版本和 remap。历史收据缺少镜像或工具版本字段时，记录历史可证实的工具链、参数和产物身份，再单独登记已核验的当前镜像和工具版本。保留这些私有收据及它们的来源。

```bash
cache_root=/cache/audiolib-linux-amd64
build_host=audiolib-release-linux-amd64
previous_inputs=/work/previous-amd64-inputs.json
pwsh -NoProfile -File tools/release-linux-amd64.ps1 -Action Register \
  -CacheRoot "$cache_root" -ExpectedHostName "$build_host"
pwsh -NoProfile -File tools/release-linux-amd64.ps1 -Action Plan -Tag "$tag" \
  -CacheRoot "$cache_root" -ExpectedHostName "$build_host" -BuildCacheLimitGiB 8 \
  -BaselineReceipt "$previous_inputs"
pwsh -NoProfile -File tools/release-linux-amd64.ps1 -Action Run -Tag "$tag" \
  -CacheRoot "$cache_root" -ExpectedHostName "$build_host" -BuildCacheLimitGiB 8 \
  -BaselineReceipt "$previous_inputs"
```

AMD64 容器可在 x64 Linux 主机上原生执行，也可在 ARM64 主机上仿真。验收收据记录实际运行环境。Linux ARM64 继续使用单独的原生计划、build target 和运行目录。

### Linux 发布容器的生命周期

Linux amd64 和 arm64 的发布构建、源码检查和诊断通过 Docker 执行时，统一从 Docker 宿主机调用 `tools/run-release-container.ps1`，在容器内运行对应的原生计划或检查命令。容器退出时由 Docker 自动删除；启动或命令异常返回时，入口还会核验当次标签并清理残留。把工作 checkout、收据和产物写入挂载目录，Cargo 缓存使用既有的独立挂载。将命令输出写入宿主机日志，重跑时直接使用挂载目录中的阶段收据。

```powershell
$mounts = @(
    "type=volume,src=$workVolume,dst=/work"
    "type=volume,src=$cacheVolume,dst=/cache/audiolib-linux-amd64"
    "type=volume,src=$registryVolume,dst=/cache/audiolib-cargo"
    "type=bind,src=$baselineReceipt,dst=/work/previous-amd64-inputs.json,readonly"
)
$job = @('pwsh', '-NoProfile', '-File', 'tools/release-linux-amd64.ps1',
    '-Action', 'Run', '-Tag', $tag, '-CacheRoot', '/cache/audiolib-linux-amd64',
    '-ExpectedHostName', 'audiolib-release-linux-amd64',
    '-BaselineReceipt', '/work/previous-amd64-inputs.json')
$containerArgs = @{
    Platform = 'linux/amd64'
    Image = $builderImage
    ExpectedImageId = $expectedBuilderImageId
    WorkDirectory = '/work/source'
    Mount = $mounts
    Command = $job
    HostName = 'audiolib-release-linux-amd64'
    User = $builderUser
    Environment = @('HOME=/work/home', 'CARGO_HOME=/cache/audiolib-cargo')
}
& ./tools/run-release-container.ps1 @containerArgs 2>&1 | Tee-Object -FilePath $buildLog
if ($LASTEXITCODE) { throw "Linux AMD64 release job exited with code $LASTEXITCODE." }
```

`$builderImage` 是本地构建镜像引用，`$expectedBuilderImageId` 是与收据一致的 `sha256:` 镜像 ID。容器入口核对平台和 ID 后按该 ID 启动，镜像标签更新不会静默改变构建输入。`$workVolume` 内含固定的 `/work/source` checkout，`$cacheVolume` 挂载已经登记的专用 target，`$registryVolume` 是 Cargo registry 卷。`$baselineReceipt` 和 `$buildLog` 使用宿主机私有路径。`$builderUser` 沿用有权读写这些目录的构建用户。若 PowerShell 位于挂载目录，可在 `$job` 中指定其容器内绝对路径。ARM64 同样通过容器入口执行自己的原生计划，挂载独立的 target 和输出目录。Docker 镜像的打包与验收继续使用已验收的原生包，见 [Linux 与 Docker 服务端交付](Rust_Linux_Docker_Release.md)。

`pwsh -NoProfile -File tools/test-release-container.ps1` 模拟容器自动删除、命令失败、启动残留及 Docker 自动清理的并发情况。`tools/test-server-docker.ps1` 覆盖 Docker 发布归档边界和验收清理。

### 发布流程模拟测试

修改执行器时运行 `pwsh tools/test-release-pipeline.ps1`，只使用自有 Git/文件夹/伪命令验证续跑、输出边界、参数、环境与产物失效，不编译应用或访问真实库。安装器使用 `tools/test-local-release-install.ps1` 验证拒绝不完整包；提供 `-RuntimePayload <已验收包>` 时在自有临时 checkout 中验证安装、重复执行、启动与数据保留，不更新工作区的真实安装。计划路由变化还需预览对应 `Plan`；本机脚本语法通过不代表 Mac、Linux 或硬件验收通过。

`test-release-pipeline.ps1 -Scope Profiles` 用伪工具验证 Windows ASIO 选择、Mac Beta 和正式标签收据、正式客户端先验收、服务端失败后续跑以及最后一次 8 GiB 清理。`test-release-linux-amd64.ps1` 模拟卷登记、父进程中断后的同卷互斥、版本间 target 复用、预算转发及镜像、工具链和 remap 输入漂移。`bash tools/test-release-create.sh` 离线测试独立文件对、失败补传和分段计时。`pwsh -NoProfile -File tools/test-release-stage-docker.ps1` 用模拟 GitHub 和上传进程验证 Docker 与原生包共用双路、第三路排队、断线后排空并回查原草稿、单路补缺、冲突暂停及重跑。

许可证前置入口用 `pwsh tools/test-release-license-preflight.ps1` 检查实际解析器在隔离元数据下的各产品/目标路由及缺件拒绝；配合 Profiles 回归检查每次续跑重新预检、失败阻断，以及材料恢复后成功构建/包/验收/安装收据的复用。这些合成测试不编译应用或访问真实库。

2026-11-09 本轮上述两项合成回归、三份改动 PowerShell 的语法检查、四份原生计划预览、文档链接与 diff 检查均通过；专用 release skill 的格式验证与四场景独立演练通过。未执行应用构建/打包、原生 Mac/Linux 验收、发布、部署、安装或缓存维护，现有应用与工作数据保持原状。
