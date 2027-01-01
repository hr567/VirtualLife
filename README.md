# 虚拟人生 · Bevy 网页重制

从 1999 年《虚拟人生》原光盘恢复的浏览器版本。Bevy 应用编译为 WebAssembly，统一管理游戏调度、原版界面、输入、像素合成、音频和资源生命周期，由 Rust 通过 Bevy WebGPU 管线绘制三种画风。游戏状态、随机数和存档在设备本地运行，网站只分发静态文件。

[在线试玩](https://virtual-life.app/) · [项目仓库](https://github.com/hr567/VirtualLife) · [存档说明](docs/architecture/storage.md) · [说明书与 AI 图鉴](docs/development/handbook.md)

已实现建角、人生阶段、事件与职业、六种小游戏、学生大赛、普通与最终战斗、物品装备、房产关系、参数页、结局和轮回。还原依据及原程序未定义行为见 [保真边界](docs/reference/fidelity.md)。机器码样本、原素材像素检查和浏览器流程测试各自覆盖不同范围，不代表已完成原 Windows 游戏全部 GUI、所有分支和设备的对照验收。

## 游戏风格

打开对应网址即可选择画面模式。游戏运行期间画面模式固定。若要更换模式，请先保存进度，再打开另一个入口并读档。

| 画面模式 | 在线入口 | 本地路径 |
|---|---|---|
| 2D 原版 | [打开原版](https://virtual-life.app/) | `/VirtualLife/` |
| 2DHD 高清 | [打开高清版](https://virtual-life.app/2dhd) | `/VirtualLife/2dhd` |
| 3D 像素立体 | [打开立体版](https://virtual-life.app/3d) | `/VirtualLife/3d` |

同一浏览器和站点下的三个入口共用存档、音量和游戏长度。增强资源加载失败时，游戏会暂停并保留当前进度。点击「重试」可在原画面模式下继续加载。

2DHD 将像素角色放入实时三维环境，使用独立的光照、投影、景深和剧情镜头。3D 使用 Blender 制作的骨骼角色、微缩棋盘和高清剧情插画。三种画风均保留原版影片。详见[画面说明](docs/graphics/graphics.md)及[美术工程](docs/artwork/README.md)。

## 项目结构

| 目录 | 职责 |
|---|---|
| [framework](framework/) | 规则与数据、Bevy 无窗口运行时、场景、输入时序和通用协议 |
| [frontend](frontend/) | 页面、浏览器适配、游戏客户端、共享 WebGPU 渲染和边缘服务 |
| [graphics-2d](graphics-2d/) | 原版素材、解码、字形和像素合成 |
| [graphics-2dhd](graphics-2dhd/) | 像素图集、舞台、镜头和 2DHD 渲染 |
| [graphics-3d](graphics-3d/) | 插画、Blender 工程、模型和 3D 渲染 |
| [tests](tests/) | 外部样本、Rust 集成测试、浏览器回归和审查工具 |
| [docs](docs/) | 开发文档、说明书和美术资料 |

根级 `tools/` 负责跨组件构建、校验和发布。运行 `pnpm check:boundaries` 检查组件依赖，工具归属和测试入口见[开发与构建](docs/development/development.md#文件归属与入口)。运行 `pnpm verify:framework` 可单独验证框架，无需下载画面素材或生成路线样本。接口和数据流见[运行架构](docs/architecture/architecture.md)。

## 本地构建

需要 Git LFS、Node.js、pnpm、Rust 和与 `Cargo.lock` 一致的 `wasm-bindgen-cli`。Rust 与 WASM target 由 `rust-toolchain.toml` 固定，Node.js/pnpm 要求由 `package.json` 固定，Rust 和 JavaScript 依赖分别由两份 lockfile 固定。版本记录见 [依赖基线](docs/development/dependencies.md)。

```sh
git lfs install
git clone https://github.com/hr567/VirtualLife.git
cd VirtualLife
git lfs pull
git lfs fsck
npm install --global pnpm@12.31.0
pnpm install --frozen-lockfile
cargo install wasm-bindgen-cli --version "$(node tools/dependencies/wasm-bindgen-version.mjs)" --locked
pnpm verify:assets
pnpm build
pnpm verify:dist
pnpm preview
```

打开 `http://127.0.0.1:4173/VirtualLife/`。开发模式使用 `pnpm dev`；修改 Rust 后需要重新生成 WASM。构建与调试步骤见 [开发说明](docs/development/development.md)。

请在 HTTPS 或 localhost 环境中打开。所有画风需要 WebGPU 并共用同一个可见画布。设备不支持时，可从提示页导出已有存档。Bevy 继续负责游戏调度、窗口输入和音频。手机可直接竖屏操作，旋转屏幕后地图和操作栏会重新排布。

正常构建使用仓库中保存的原始素材、规则目录、影片衍生文件和固定字形图集，不需要光盘、原 EXE、Windows 字体、Ghidra、Python 或 FFmpeg。素材使用 Git LFS，部署产物包含实际文件，浏览器不调用 Git LFS 接口。

## 操作与存档

打开网页即启动游戏。画布随网页大小、屏幕方向和设备像素密度自动调整。宽屏能看到更宽的地图，手机竖屏会显示更多纵向区域，状态栏在上，常用操作移到底部。人物、文字和影片保持原有比例。网页版不自动隐藏浏览器地址栏，`F11` 由浏览器处理。手机可直接点按游戏画面。启动或切换场景超过一秒时，右上角会短暂显示加载提示。确认退出后，若标签页无法关闭，游戏会回到主菜单。

主菜单创建角色后，点击骰子推进人生。原版按钮、文字、人物和动画都绘制在 Bevy 画布内，支持鼠标、键盘及触控。地图镜头随人物移动。右键关闭地图总览，触控长按提供右键等效操作。地图按 `F` 切换帧率显示。主菜单“游戏选项”可调节总音量，并可选 130、150、210、250、290 五档长度。

启动时播放原版片头，建角后播放带旁白和字幕的开场剧情。按 `Escape` 可跳过；触屏点按影片可执行同一操作。事件对白支持点击整个画面继续。人物进场、背景特效、生日、发薪、升降职和临终提醒按原顺序显示；完整演出结束、回到稳定地图后方可保存。

存档使用原版八槽与 `save0.n2` 至 `save7.n2` 二进制格式，支持与 Windows 原版互相读取，没有投骰前自动存档。本地存储暂不可用时，可在稳定地图的存档界面选择「导出当前进度」。旧 Bevy 网页槽位和 JSON 文件先建立不可变备份，再恢复中途状态并在合法保存点转换；旧原件继续保留。清除网站数据会删除本地存档，重要进度应导出保存。格式、校验、迁移和原机器码互操作证据见 [存档说明](docs/architecture/storage.md)。

客户端按当前场景和临近人生阶段预测下载素材，后台最多并发两个请求，并优先让出前台读取。隐藏页面、离线、省流量和 2G 网络会暂停启动预下载。资源校验后持久缓存；尚未缓存的内容仍需联网。新版本等待旧页面关闭后接管。

## 验证与发布

```sh
pnpm verify:framework
pnpm verify:quick
pnpm verify:manual
pnpm test:core
cargo run --locked --release -p virtual-life-integration --example validate_assets -- graphics-2d/assets/game/objects
pnpm build:test
pnpm exec playwright install chromium
pnpm test:web
pnpm build:cloud
pnpm test:production
```

`test:core` 会先生成路线探针和浏览器场景，首次检出也可直接使用。测试站点位于 `output/test-site/`，独立编译确定性输入和时间接口。生产站点位于 `dist/`，不启用测试输入接口。`pnpm test:graphics` 复核原版像素、横竖屏布局、设备像素密度、触摸、风格切换、存档恢复和降级。

[CI](.github/workflows/ci.yml) 自动验证拉取请求和 `main` 推送。当前 `main` 的推送 CI 成功后，[部署工作流](.github/workflows/deploy.yml)自动发布到生产环境，直接复用该次 CI 的已验证产物，保留期 7 天。预览、重试和回滚可手动触发。首次配置可用 `pnpm check:deploy-env` 检查生产环境。详见[发布与回滚](docs/development/maintenance.md)和[贡献指南](CONTRIBUTING.md)。生成的 WASM 绑定、`dist/`、测试报告和研究数据库不提交。验收层次与复核方法见 [验证说明](docs/development/validation.md)。

更多细节：[运行架构](docs/architecture/architecture.md) · [资源格式与提取](docs/reference/resources.md) · [依赖冻结](docs/development/dependencies.md) · [音频时钟](docs/architecture/audio.md) · [保真边界](docs/reference/fidelity.md)。

[已复核的网页体验](docs/reference/web-experience.md) · [光盘审查档案](docs/research/disc-audit-2026-11-18.md)
