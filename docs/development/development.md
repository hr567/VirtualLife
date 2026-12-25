# 开发与构建

## 环境

目标产物是 Bevy WASM 与 WebGPU 网页客户端。Rust 工具链及 `wasm32-unknown-unknown` target 由 `rust-toolchain.toml` 固定，Node.js 与 pnpm 要求由 `package.json` 固定。依赖版本及冻结依据见 [依赖基线](dependencies.md)。原生测试还需要当前平台的 Rust 链接器。

先取得 Git LFS 实体素材，再安装 JavaScript 依赖与匹配的绑定工具：

```sh
git lfs pull
git lfs fsck
npm install --global pnpm@12.16.1
pnpm install --frozen-lockfile
cargo install wasm-bindgen-cli --version "$(node tools/dependencies/wasm-bindgen-version.mjs)" --locked
pnpm verify:assets
```

`tools/build/build-wasm.mjs` 会核对 CLI 版本是否与 Cargo lockfile 一致。不要单独升级 CLI，也不要手动修改生成的 `frontend/src/wasm/` 绑定。

Windows PowerShell 中将绑定工具安装命令写为 `cargo install wasm-bindgen-cli --version (node tools/dependencies/wasm-bindgen-version.mjs) --locked`。

## 文件归属与入口

| 工作 | 修改位置 | 先运行的验证 |
|---|---|---|
| 规则、协议与无窗口运行 | `framework/{core,protocol,runtime}` 及 `framework/data` | `pnpm verify:framework` |
| 规则提取、目录生成与核验 | `framework/tools/{extraction,catalogs,verification}` | 相应导出器的校验模式 |
| 页面、浏览器与共享管线 | `frontend/src`、`frontend/client/{web,render,render-common}` | `pnpm build:test` |
| 三种画风 | 各自目录的 `src`、`assets` 和制作工具 | `pnpm test:artwork`、`pnpm test:graphics` |
| 测试与对照证据 | `tests/{integration,regression,browser,scenarios,fixtures,support}` | `pnpm test:core`、`pnpm test:web` |
| 开发说明、原版资料与美术说明 | `docs/{architecture,development,reference,research,graphics,manual}` | `pnpm verify:manual` 验证说明书 |

根级 `tools` 只放跨组件构建、发布、依赖、资源路由和校验。用于重放、浏览器验收、CI、原版观察及样本校验的工具归 `tests/tools`。新增资源先核对 `tools/resources/layout.json`，其有序路由由 Node、Python 和 Rust 测试共用。站点仍发布 `assets/` 路径。原版参考记录中的旧工具标识保留为证据。

新增规则回归时优先通过公开命令和快照验证，在 `tests/integration/tests/public_core.rs` 注册外部模块。确需访问内部状态时，在对应的 `tests/regression` 子目录登记模块。框架内部单元测试仅使用自身规则数据。每次移动用例后运行 `pnpm test:ci` 和 `cargo test --locked --workspace --all-targets`。

## 开发循环

```sh
pnpm dev
```

启动前会构建 Rust WASM。Vite 处理网页引导与静态文件；Rust 源码修改后需要另行运行 `pnpm wasm` 并刷新页面。生产构建与本地预览：

```sh
pnpm build
pnpm verify:dist
pnpm preview
```

预览地址为 `http://127.0.0.1:4173/VirtualLife/`。Rust 在 Bevy 渲染图中提交 WebGPU 命令；游戏调度、键鼠触控和音频仍由 Bevy 管理。

正常构建仅使用已提交的素材、规则、影片衍生文件和固定点阵字库。Python、Ghidra、原程序、FFmpeg 和本机 Windows 字体仅在重新生成相关研究证据或衍生资源时需要；当前文泉驿字库的重建只需 Python 标准库，不需要 Windows 字体或 GDI。`python graphics-2d/tools/export-bitmap-font.py --check` 默认从已提交的字体源码档案在内存中读取固定 BDF，核验生成结果；无需准备 `research/`，也不在磁盘解压来源。来源哈希、许可证和字符覆盖记录在字库目录中。显式来源目录可用 `--source-dir` 指定。原版位图文字继续读取原素材。

## 修改边界

- 原版规则、共享随机数、事件执行和存档状态在 `virtual-life-core`。改动应附对应原指令、数据表或固定样本依据，并运行相关差分测试。
- 生命周期、输入时序、原版场景、音频指令和预取规划在 `virtual-life-app`。场景中的位置均为原版逻辑像素；新增输入应复用有序输入路径，并明确按下、释放、悬停与暂停语义。
- `frontend/client/web` 与 `frontend/src/` 适配浏览器平台能力，`frontend/client/render` 调度各画风。像素合成在 `graphics-2d`，增强画风分别在 `graphics-2dhd` 和 `graphics-3d`。增强画质和辅助控件复用 Rust 给出的图层、标签、命令和可用状态，不维护第二份游戏状态、随机流或游戏循环。

原版逐帧规则与毫秒动画不统一改为固定步长模拟。资源路径通过 manifest 解析；原素材和机器码 fixtures 不应为迎合新实现而重新生成。修改原始解释结果前，先核实 [保真边界](../reference/fidelity.md)。

## 历史样本

框架的构建、运行和无窗口测试均无需执行离线提取工具。重新提取规则、动画或音频证据时，工具可能需要原程序、光盘素材和历史输入。职业、入场光效、地图事件、薪资和精灵升级的五个音频采集脚本保留采集时的清单摘要 `48b61258…`。它与当前清单的 `b33c39ac…` 不同。复现这些历史采集时使用对应版本的输入，常规回归直接读取 `tests/fixtures/` 中的固定样本。

## 测试产物

```sh
pnpm verify:framework
pnpm verify:quick
pnpm verify:manual
python tests/tools/fixtures/test_bitmap_font.py
pnpm test:core
cargo clippy --locked --workspace --all-targets -- -D clippy::correctness -D clippy::suspicious
cargo run --locked --release -p virtual-life-integration --example validate_assets -- graphics-2d/assets/game/objects
pnpm build:test
pnpm exec playwright install chromium
pnpm test:web
pnpm build:cloud
pnpm test:production
```

`pnpm test:core` 先运行 `pnpm test:fixtures`，再执行 `cargo test --locked --workspace --all-targets`。若直接运行 Cargo，请先生成 `output/life-probes/`，否则使用路线样本的测试会因缺少输入而失败。

`test:fixtures` 先执行 `test:lives`：通过公开命令跑男性、女性、大学和迷失路线，保存自然到达的地图状态。随后使用 `test-support` 特性严格恢复并生成当前格式的场景，输出到忽略的 `output/bevy-scenarios/`。历史 `tests/fixtures/browser-*.json` 仍保留为还原与测试证据，不是生产客户端的兼容导入格式。

路线生成最多并行两个进程，分别写入独立目录，全部成功后按 seed 1、seed 4 的顺序合并，保留共享快照的覆盖顺序。`complete_life` 可用 `--output-dir <dir>` 指定本次运行的完整输出目录；省略时沿用默认布局。路线探针和场景导出器均使用 release 构建。

`build:test` 单独启用 `test-api` 并输出到 `output/test-site/`。测试接口只在相应编译特性及 localhost 条件同时满足时接受控件、按键或帧时间输入，不提供任意修改游戏状态的接口。Playwright 默认在本机 4173 端口启动该测试站点。完整回归请保留默认端口，部分小游戏用例校验完整页面 URL；如自行提供服务器，可设置 `PLAYWRIGHT_EXTERNAL_SERVER`。

`pnpm build:cloud` 重新生成无测试接口的根路径 `dist/`。`pnpm test:production` 用临时本机服务检查主菜单、设置、测试接口隔离和离线重载。浏览器默认使用 Playwright 配套 Chromium，也可用 `PLAYWRIGHT_EXECUTABLE_PATH` 指定本机可执行文件。开发子路径构建用 `pnpm build` 和 `pnpm verify:dist`。测试产物目录、生成绑定、研究资料和输出证据均不作为源码提交；测试源码与固定 fixtures 应正常保存。各层验收解释见 [验证说明](validation.md)。

`pnpm verify:source` 对应无 LFS 的 `quick`，包括格式、类型、依赖、CI、平台和边缘逻辑测试。`pnpm verify:quick` 还会执行格式与画面素材测试，要求完整 LFS 文件。仅改动 README、贡献指南和 docs 下 Markdown 的 PR 可通过快速验证结束。main 以完整 SHA 为发布单位，已有成功且未过期的同提交候选时可跳过重复的完整验证。

`prepare` 检查素材、说明书、Clippy 与衍生资源，生成四条路线及场景，构建测试站点。随后 `pnpm build:candidate` 只构建一次无测试接口的客户端和 R2 内容包，分别生成两种 Worker 配置并执行部署演练。CI 已执行源码检查时才传入 `--source-checked`。常规本地构建仍检查类型。

CI 和部署共用 [Chromium 安装步骤](../../.github/actions/chromium/action.yml)。Playwright 安装系统库和字体时，临时 APT 配置只读取运行器的 Ubuntu 官方源，保留签名校验，避免其他软件源中断浏览器任务。

原生测试、830 帧画面审查和 16 个浏览器分片在准备完成后并行运行。分片按同一份完整清单轮流领取用例，将相邻的高耗时图形场景分散到不同机器。每片用 Playwright 的 `--test-list` 和一个 WebGPU worker 执行，保留 45 分钟执行预算，任务另留时间安装依赖和上传故障证据。最终 `build` 从矩阵取得分片总数，逐项检查报告编号、测试 ID 和所属分片，合并 blob 报告并与完整清单比对。每个用例必须恰好成功执行一次。`pnpm test:ci` 覆盖报告、候选包来源和发布限制。发布及回滚见[维护说明](maintenance.md)。

历史 CPU 合成基准及逐字节等价性验证见 [Bevy 性能优化记录](../research/performance-2026-10-30.md)。
