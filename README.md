# 虚拟人生 · Bevy 网页重制

从 1999 年《虚拟人生》原光盘恢复的浏览器版本。Bevy 应用编译为 WebAssembly，统一管理游戏调度、原版界面、输入、像素合成、音频和资源生命周期，由 Canvas 2D 呈现原版 640×480 画面。游戏状态、随机数和存档在设备本地运行，网站只分发静态文件。

[在线试玩](https://hr567.github.io/VirtualLife/) · [项目仓库](https://github.com/hr567/VirtualLife)。GitHub Pages 发布路径为 `/VirtualLife/`；仓库内实现和线上已部署版本可能不同。

已实现建角、人生阶段、事件与职业、六种小游戏、学生大赛、普通与最终战斗、物品装备、房产关系、参数页、结局和轮回。还原依据及原程序未定义行为见 [保真边界](docs/fidelity.md)。机器码样本、原素材像素检查和浏览器流程测试各自覆盖不同范围，不代表已完成原 Windows 游戏全部 GUI、所有分支和设备的对照验收。

## 本地构建

需要 Git LFS、Node.js、pnpm、Rust 和与 `Cargo.lock` 一致的 `wasm-bindgen-cli`。Rust 与 WASM target 由 `rust-toolchain.toml` 固定，Node.js/pnpm 要求由 `package.json` 固定，Rust 和 JavaScript 依赖分别由两份 lockfile 固定。版本记录见 [依赖基线](docs/dependencies.md)。

```sh
git lfs install
git clone https://github.com/hr567/VirtualLife.git
cd VirtualLife
git lfs pull
git lfs fsck
npm install --global pnpm@12.16.1
pnpm install --frozen-lockfile
cargo install wasm-bindgen-cli --version "$(node tools/wasm-bindgen-version.mjs)" --locked
pnpm verify:assets
pnpm build
pnpm verify:dist
pnpm preview
```

打开 `http://127.0.0.1:4173/VirtualLife/`。开发模式使用 `pnpm dev`；修改 Rust 后需要重新生成 WASM。构建与调试步骤见 [开发说明](docs/development.md)。

目标客户端是网页，需在 HTTPS 或 localhost 环境中打开。显示统一使用 Canvas 2D，直接呈现 Rust 合成的 RGBA 像素；Bevy 继续负责游戏调度、窗口输入和音频。手机以横屏操作为宜。玩家无需安装 Rust 或 Bevy。

正常构建使用仓库中保存的原始素材、规则目录、影片衍生文件和固定字形图集，不需要光盘、原 EXE、Windows 字体、Ghidra、Python 或 FFmpeg。素材使用 Git LFS，部署产物包含实际文件，浏览器不调用 Git LFS 接口。

## 操作与存档

主菜单创建角色后，点击骰子推进人生。原版按钮、文字、人物和动画都绘制在 Bevy 画布内，支持鼠标、键盘及触控。画面保持 4:3，地图镜头随人物移动。右键关闭地图总览，触控长按提供右键等效操作。地图按 `F` 切换帧率显示，`F11` 由浏览器处理。主菜单“游戏选项”可选 130、150、210、250、290 五档长度。 在窄竖屏上，画布下方会显示当前可用的快捷操作。资源等待较长时会显示加载状态。

启动时播放原版片头，建角后播放带旁白和字幕的开场剧情。按 `Escape` 可跳过；触屏点按影片可执行同一操作。事件对白支持点击整个画面继续。人物进场、背景特效、生日、发薪、升降职和临终提醒按原顺序显示；完整演出结束、回到稳定地图后方可保存。

存档使用原版八槽与 `save0.n2` 至 `save7.n2` 二进制格式，支持与 Windows 原版互相读取，没有投骰前自动存档。旧 Bevy 网页槽位和 JSON 文件先建立不可变备份，再恢复中途状态并在合法保存点转换；旧原件继续保留。清除网站数据会删除本地存档，重要进度应导出保存。格式、校验、迁移和原机器码互操作证据见 [存档说明](docs/storage.md)。

客户端按当前场景和临近人生阶段预测下载素材，后台最多并发两个请求，并优先让出前台读取。隐藏页面、离线、省流量和 2G 网络会暂停启动预下载。资源校验后持久缓存；尚未缓存的内容仍需联网。新版本等待旧页面关闭后接管。

## 验证与发布

```sh
pnpm test:formats
pnpm test:platform
cargo test --locked --workspace
cargo run --locked --release -p virtual-life-core --example validate_assets -- assets/game/objects
pnpm test:fixtures
pnpm build:test
pnpm exec playwright install chromium
pnpm test:web
pnpm build
pnpm verify:dist
```

测试站点位于 `output/test-site/`，独立编译确定性输入和时间接口；生产站点位于 `dist/`，不启用测试输入接口。浏览器测试统一执行 Canvas 2D，核对原素材像素、真实交互、音频和存档。`display.spec.ts` 另覆盖禁用图形加速的启动、静止画面缩放与高分屏重绘；显示不依赖显卡适配器探测或后端切换。

`main` 的 GitHub Actions 在资源、Rust、平台、浏览器及静态产物检查通过后发布 Pages，产物上限为 1,000,000,000 字节。生成的 WASM 绑定、`dist/`、测试报告和研究数据库不提交。验收层次与复核方法见 [验证说明](docs/validation.md)。

更多细节：[运行架构](docs/architecture.md) · [资源格式与提取](docs/resources.md) · [依赖冻结](docs/dependencies.md) · [音频时钟](docs/audio.md) · [保真边界](docs/fidelity.md)。

[已复核的网页体验](docs/web-experience.md) · [光盘审查档案](docs/disc-audit-2026-11-18.md)
