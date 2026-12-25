# 还原依据与验证边界

本项目以光盘中的 `N2Game.exe`、资源文件和数据表为依据。`framework/data/catalog/rules.json` 的 `sourceSha256` 固定原程序版本，各导出工具保留虚拟地址。原安装器、EXE、Ghidra 数据库及反编译输出只保存在忽略的 `research/` 目录。

## 证据链

| 子系统 | 原程序位置 | 实现与对照 |
|---|---|---|
| 随机数、角色初始化、年龄推进 | `0x45dec1`、`0x4144c0`、`0x4159a0` | `rng.rs`、`character.rs`、`original-core.json` |
| 原建角按钮、日期、星座与文字 | `0x421490`、`0x422086`、`0x40e580` | `native-profile.json`、固定 GDI 索引观察、原位图字库像素检查；月切换保留原日值，二月表为 29 日 |
| N1 Group 解释器、条件、结果 | `0x40c2e0` 及其调用函数 | `legacy_vm.rs`、`original-vm.json` |
| N1 对白与选择绘制 | `0x40b430`、`0x409d70`、`0x40b6a0` | 原字库、GBK 字节分行、五行坐标、选择箭头与原按键；最长实际对白的独立像素断言 |
| N1 立绘与事件表现 | `0x40a190`、`0x40a610`、`0x40abe0`、`0x40b1a0`、`0x40b360` | 特殊主角表情、对白逐次换图、零编号保留、背景滚动与八种效果、45 帧背景准备及人物进退场；原 x87 波纹表保存在 `native-events.json` |
| 地图通知与工资表现 | `0x41ba90`、`0x41bdb0`、`0x423b70`、`0x424210`、`0x410350` | 生日和临终图片、工资与升降职、能力满级；文字坐标和降职弹跳直接由原始机器码导出，展示队列可暂停；仅旧网页迁移档恢复未完演出 |
| 启动与新人生开场 | `0x423430`、`0x453660`、`0x451e40`、`0x452260` | `n2open`、`aopen01` 无损转码及逐帧/音频校验，原 17 条字幕和 `enter.wav`，与既有 `aopen02` 分段影片合成；Escape 和触控跳过 |
| 地图装饰与神灵 | `0x417550`、`0x41e130`、`0x41f5c0` | `spirits.rs`、`original-map-load.json`、`original-spirits.json` |
| 职业、工资、轮回 | 职业与阶段相关表，`0x41b0c0` | `original_rules.rs`、`original-payday.json`、`original-reincarnation.json` |
| 商店、房产、关系、装备研究 | `0x4399b0`、`0x43a7b0`、`0x42a550`、`0x438480`、`0x43d130` | `shops.rs`、`relationships.rs`、`equipment.rs` 及对应 fixtures |
| 六种小游戏 | `0x4265a0`、`0x429350`、`0x456af0`、`0x451690`、`0x445df0`、`0x40e1e0` | `gas.rs`、`minigames.rs`、`hammer.rs`、`fire.rs`、`firebee.rs`、`fist.rs` |
| 拳击动画表面保留 | `0x40d148`、`0x40d924`、`0x40db2a`、`0x40db9e` | `original-fist-draws.json` 固定四个FLC对象的构造、严格时间条件和解码后绘制关系；连续命中时逻辑帧可为-1，仍绘制该对象上次解码的帧。旧网页中途档没有历史缓存时使用零初值，不推测被丢弃的表面 |
| 学生大赛 | `0x44c010`、`0x44a4d0`、`0x4495a0` | `competition.rs`、`competition_run.rs`、逐帧大赛 fixtures |
| 普通战斗、最终战 | `0x433680`、`0x443b40` | `battle.rs`、`final_battle.rs`、原始机器码对照 fixtures |
| 普通战斗必杀技四字图 | `0x42f400`、`0x433785..0x4339a8` | `original-battle-portraits-gdi.json` 的完整构造矩阵、保留索引及阶段优先选图；旧 `Portraits` 字段实际指四字效果图，详见[调色板证据](../graphics/native-ui-palette.md) |
| 普通战斗手牌、组合牌及神助绘制 | `0x432878`、`0x431ed5`、`0x42f1f0` | `original-battle-card-draws.json` 记录 249 帧、1,532 次原位图调用；组合牌完整 GDI 与 FLC 透明掩码、神助原生解码像素另有独立证据，保留压缩手牌前及阶段切换当帧的绘制 |
| 普通战斗固定 BMP 配色 | `0x433785..0x4339a8`、`0x42f400` | `original-battle-retained-gdi.json` 覆盖 8,370 个构造上下文和 78 份位图；背景、面板、卡片及控件保留实际 GDI 目标索引，背景 3 的 `255→45` 错色由独立原机器码和真实 PixelCanvas 复现 |
| 普通战斗 HUD 绘制 | `0x430f20`、`0x42fc30`、`0x45a090`、`0x458e40` | `original-battle-hud-draws.json` 恢复实际血条、倒计时、按钮及填充调用，完整核对 2,968 帧并保留 38 帧绘制；反序填充另由现代 Windows 无窗口 DirectDraw 实测核对 |
| 普通战斗伤害文字 | `0x43117a`、`0x4312fa`、`0x458ba0`、`0x458c90` | `original-battle-damage-text.json` 实际执行原 CRT 格式化、GBK 拼接及字体、文字 wrapper，观察最终 TextOutA 字符串和参数；2,620 帧旧状态逐字段匹配，保留 61 帧；GDI 为隔离边界，字形继续采用已批准的文泉驿适配 |
| 普通战斗提示及阶段末帧 | `0x432fd6`、`0x4330dd`、`0x4345c3`、`0x4345ee`、`0x45ba70` | `original-battle-phase-draws.json` 实际执行提示构造、完整分词、换行、裁切及提交顺序；9 次 Intro 提交、1,894 帧完整规则前缀及无奖励退出，固定 `(120,360)` 的 `400×100` 视口；文字度量隔离契约与文泉驿像素适配明确区分 |
| 普通战斗攻防数字 | `0x433e3d`、`0x433e61`、`0x434027` | `original-battle-power-text.json` 逐字段核对两条实际装备路线的 58 帧，记录接受攻击前的数字及下一帧；保留绘制时值与提交后装备加成值的区别，不把重复同值绘制误算为新数值 |
| 奖励计数音效 | `0x453b00`、`0x453e30`、`0x45a420`、`0x45a370` | `original-bonus-audio.json` 实际执行 1,529 帧旧前缀及 34 帧严格间隔样本，记录 182 次回卷、停止、播放调用；不以数字初始化或跳过后的零值推断声音 |
| 同时刻战斗声音 | `0x433680`、`0x45a370`、`0x45a3e0` | `original-battle-audio-calls.json` 保留完整 16 帧前缀及同一 1,600ms 时刻的四次原输入迭代；24 次声音设备调用和 92 次输入查询不按毫秒合并 |
| 战斗帮助提交与返回 | `0x432de0`、`0x433ce6`、`0x433ceb`、`0x433d03` | `original-battle-help.json` 记录 39 次独立帮助提交、完整 840 帧控制及 800 帧 F1 前缀；11 次嵌套帮助提交、未清屏的同轮继续绘制、下一轮期限检查及奖励提交分别保留；敌名和问号原绘制纳入完整参考 |
| 最终战攻防及手牌提交 | `0x4435d8`、`0x443665`、`0x45ab10` | `original-final-battle-draws.json` 核对 400 帧全部规则与 RNG，记录 800 次数字、1,793 次手牌及 8 次选中动画绘制；实际构造的选中/悬停 FLC 独立使用 85/100ms 间隔。数字函数没有字体选择调用，文泉驿 14px 是现行环境适配，不能据此声称历史 GDI 字形完全一致 |
| 最终战末提交及趋红 | `0x4452b0`、`0x44533c`、`0x457100`、`0x457050` | `original-final-ending.json` 以Visual Studio反汇编和原PE字节验证旧前表面的83轮趋红及830ms最早提交、胜利直接末提交与无等待暗化；受控原向量续程比较独立FLC索引像素和领域结算，不等同于原GUI或物理刷新时序 |
| 日常道具、装备与参数页 | `0x404630`、`0x405c60`、`0x406a30`、`0x401550` | `inventory.rs`、`inventory_view.rs`、`status.rs` 与对应机器码样本 |
| 住宅与投资转场 | `0x457260`、`0x457470` | `transition.rs`、`original-transitions.json`，24 组场景、500 次扫描及 173,701 次原始像素复制 |
| 地图总览与总音量 | `0x402800`、`0x4032a0` | 原素材缩略地图、人物与神灵标记、总音量控件及导出元数据 |
| 人生评价、影片、字幕和轮回选择 | `0x44d010`、`0x452260`、`0x452de0`、`0x41c040` | `ending_summary.rs`、`epilogue.rs` 及对应 fixtures |
| 失败/胜利片尾分支 | `0x452260` | `original-epilogue-outros.json`：真实分支选择 03/04，四个独立机器码边界帧；媒体完成时钟为确定性替身 |
| FLIC 与位图 | `0x458030`、`0x457d00`、`0x457dc0`、`0x457ea0`、`0x45cf40` | 有界解码器、全素材检查及原 GDI 调用采样 |

`tools/original-*-vectors.py` 在 Unicorn 中执行原始 x86 指令，替换图形、输入、声音与系统时间等外设调用，输出可提交的 JSON 样本。Rust 测试将数值、随机数状态、帧时钟和有关绘制状态与这些样本比较。输入、时间和内存基线保存在各生成脚本或 fixture 中；不能把局部机器码对照等同于整个 Windows 程序的端到端验证。

Ghidra 的反编译输出只作为阅读辅助；遇到丢失分支或不准确类型时，以实际指令与隔离执行结果为准。公开的脚本可重新导出证据，但构建和 CI 使用已保存样本，不需要运行原 EXE。

按当前验证约定，后续逻辑对照使用 Visual Studio `dumpbin /disasm`，不再启动原游戏获取画面。`tests/tools/original/export-original-map-lifecycle.mjs --check` 对原 EXE 的实际机器字节核验光柱调用、回合结算顺序、音乐生命周期及动画按钮更新；固定证据位于 `tests/fixtures/original-map-lifecycle.json`，不会成为游戏运行或发布构建的依赖。

2026-11-16 扩充该证据的音量原始拖动像素与地图总览绘制顺序；新增 `original-battle-button.json` 区分按钮显示和攻击有效条件，`original-shop-result.json` 固定商店成功/失败提示的严格计时和释放输入，`original-ending-subtitle.json` 固定字幕居中及结束图按住鼠标退出。静态指令检查与浏览器结果分别记录在[修复记录](../research/restoration-2026-11-13.md)，不将局部检查扩大为整款游戏完全一致的结论。

随后补回原版直接显示八个可选点数的交互：炮台及Enter仍随机，取消额外Space/数字键快捷操作；共边释放优先较小点数，并在成功合成原按下帧后才提交一次选择。`original-dice-input.json`保存619条指令证据。`original-native-overview-gdi.json` 和 `original-overview-sampling.json` 保存现代 Windows 的离屏色表和采样观测。现行网页总览用素材原色和最近邻采样，回归覆盖不透明地形、镜头框裁剪及标记位置。

关系问答的同帧输入按 `original-relationship-input.json` 中169条原指令取最后键盘记录、先键盘后鼠标且最多提交一题；VS开场按 `original-battle-versus-gdi.json` 中75张完整BMP的离屏观察转换索引。捕鱼和跟踪的两项原生访问标记按 `original-minigame-save-flags.json` 同步，原程序不使用它们跳过说明。修复前证据、旧档边界和本轮验证范围见[修复记录](../research/restoration-2026-11-13.md)。

`framework/tools/extraction/export-native-events.py` 另外执行原 `0x425020`（调用方传入幅度 10）、`0x424210` 和 `0x410350`，保存波纹表、240 组升降职排版及完整降职弹跳。只替换字符串格式化、绘图、分配和系统等待等外部操作。浏览器回归 `restoration.spec.ts` 使用正常校验的旧网页迁移场景；新增的八个隔离场景明确标识原 N1 节点和测试前置条件，不冒充完整人生公开路线。旧 Bevy 对白存档中的正数立绘参数用于只读显示修正，不改写原存档 checksum 或随机数。

## 已确认的原始数据边界

- 2026-11-13 按明确授权加入版本 1 修正层，原始目录和原机器码观察样本不改。事件表仅匹配完整原值后应用六条修正，见 `core/src/corrections.rs`。算命使用分隔符解析完整分数和独立结果索引；32 按两个实际结果、33 按三道题的前三行分数、37 按多位数、38 保留第四结果。修正后的预期与原始异常样本分开测试。
- “阻止政府调查”按 26288 的字段错位与 26289 的对白操作码修复后继链。已经保存为节点 0、且没有前驱证据的旧网页阻断档仍保留原件并拒绝自动转换，不能从当前节点猜出玩家之前的选择。
- 最终战奖励卡改为独立有界集合，避免第 33 张起与道具标记别名、第 37 张起覆盖指针；合法奖励继续保留，普通商店仍遵守原数量上限。装备研究修复满八格时未更新随身栏及 ID 0 分支；空人生历史也能显示完整评价。这些明确修复不再按原 bug 重现，逐项依据见 [修复记录](../research/restoration-2026-11-13.md)。
- 2026-11-16 按用户确认，住房奖励保留购买时的完整结算及9999上限；Escape松开只跳过当前属性动画并补齐显示值，继续其余属性。原程序逐位落下才累加、提前退出可能少领奖励的缺陷不复刻；原指令证据仍保存在 `original-housing-input.json`，不改写原资源或原始异常预期。
- `w25w1b.flc`的24帧使用0..40索引、透明键10，未使用原角色保留段162..201；隔离执行原上传/解码链与独立解码逐帧一致。沿用角色自身色表作为原资源缺陷修正，避免复刻共享地形色表导致的整帧错色，详见[调色板基线](../graphics/native-ui-palette.md)。
- 该角色色表例外也适用于读档光柱和职业变身。另补回 `longlife` 在 `(541,34)` 绘制的原头像底板，采用原 HUD 色表和遮挡顺序；当时的双后端浏览器逐像素检查及正常时钟生产包验收通过，历史记录不代表当前构建重新执行。用户已明确批准 `pm06a09.bmp` 每状态 12 个透明圆角作为素材缺陷修正保留。普通地图现按初始、原生读档、行走预加载三个阶段保留图块构造索引和九槽生命周期，不能用总览的最终色表统一重算；验证范围见[本批记录](../research/restoration-2026-11-13.md)。
- 普通地图缓存的 86 个原机器码步骤、1,000 个构造色表和 1,302 个远古循环色表上下文分别保存在 `original-map-cache.json` 与 `original-map-gdi.json`。旧网页录制若缺少历史缓存或完整路线元数据，只能按入口与当前位置初始化，不能凭当前快照恢复过去被替换图块的构造索引；这不影响正式原生档按原版新建表面的读取语义。
- 结局字幕和历史中的部分字段未由原构造函数初始化。差分样本使用清零对象内存与从零开始的相对时钟。这是可复现的基线，不能证明任意旧进程堆内容下的行为相同。
- `play/h.flc`、`play/top.flc`、`play/top_h.flc`、`play/water_2.flc` 未被原版 `play.mmi` 引用，其中存在超过图像范围或声明块范围的数据。原解码器对前两者发生图像越界写，`water_2` 的隔离执行发生非法写。原文件保持字节不变，网页解码器拒绝它们；验证只允许清单中固定哈希、长度与错误类型的四个例外，并检查它们仍未被地图引用。
- 两张 `PM0P` BMP 声明 255 个调色板项但使用索引 255。按原 `LoadImageA(0x2010)` 调用在当前 Windows GDI 中采样，缺失项补黑；对应完整图像哈希已存入 `original-bmp.json`。这不是 Windows 9x 的屏幕采样。
- 参数页心形图标与血条按创建时的完整调色板，采用当前 Windows `LoadImageA` / `StretchBlt` 的实测索引映射。`export-status-gdi.py` 可重新生成或以 `--check` 核验 62 种头像对应的映射、源文件及完整像素哈希；[Microsoft 的 DdGetDC 契约](https://learn.microsoft.com/en-us/windows/win32/api/ddrawgdi/nf-ddrawgdi-ddgetdc) 说明了无独立调色板的 8 位表面如何共享显示设备色表。另对原生属性商店、普通商店、装备研究、职业和学校考试采样六种构造色表下的 151 张 BMP，保留原调色板范围并在转换后检查透明色键，详见[原生界面调色板证据](../graphics/native-ui-palette.md)。这些均为可复现的现代 GDI 基线，尚非 Windows 9x 全屏画面的像素验收。
- 原程序的整数回绕、符号截断、一次帧更新、随机调用顺序按证据保留；上文明确列出的缺陷通过独立修正层处理。网页平台的输入采样和可见帧间隔仍可能与历史设备不同。

## 平台验收范围

当前 Bevy WASM 应用管理游戏调度、可见界面描述、输入、GPU 合成、音频和场景生命周期，WebGPU 负责显示。规则核心继续使用原机器码 fixtures，Rust 表现测试从原素材推导坐标、帧区域与资源引用；浏览器用例位于 `tests/browser/`。旧 TypeScript 视图与其 DOM/Worker 测试已经移除，旧客户端曾通过的流程不能直接计入当前客户端验收结果。

经用户明确允许，原先使用 GDI 的文字改用文泉驿点阵宋体 0.9.9，作为接近原风格的成熟中文点阵字体。`framework/data/catalog/glyphs.json` 与固定 1bpp 字库记录共享字符顺序、字号来源、来源哈希和许可证；客户端不依赖系统字体，也不再为各字号逐字保存 GDI 度量与 alpha 图集。字号、逻辑字距、行高、裁剪和控件热区继续按原版证据实现；粗体和缩放采用统一规则，不逐字调整。替代文字的字形允许与原版不同，不能再将其像素结果称为原版 GDI 一致性证明。原版位图字库、图像素材和参数页已采样的 GDI 索引映射继续保留，游戏规则、随机流与时序不因此改变。

测试构建独立启用确定性输入/时间特性，生产构建不启用该接口。当前浏览器回归统一使用 WebGPU，触控用例通过移动视口与输入模拟。某次构建或原素材像素检查成功不代表所有界面、全玩法流程或设备已执行；每次结果应对应测试报告、截图、浏览器环境与退出码。具体检查层次见 [验证说明](../development/validation.md)。

Android Chrome、iPhone/iPad Safari 真机尚未验收。原程序静态指令、隔离执行及网页截图各自证明对应范围，尚不能证明历史 Windows 设备的完整显示与混音结果一致。

## 本地重建研究资料

```sh
node tools/resources/extract-assets.mjs --disc E:\
python -m pip install --target research/tools/python-packages -r tests/tools/original/research-requirements.txt
python frontend/tools/transcode-ending-videos.py --ffmpeg /path/to/ffmpeg
python framework/tools/extraction/export-all-tables.py
```

转码会验证每一帧解码图像及音频样本与源文件一致。然后运行资源、Rust、完整解码及浏览器测试。`export-all-tables.py` 按依赖顺序调用所有规则导出器；不要仅重跑基础规则导出器后把缺少后续表的目录发布。

Ghidra headless 可使用 `tests/tools/original/ghidra/ExportAnalysis.java` 导出本地函数与交叉引用。各 `original-*-vectors.py` 是独立的验证入口，详细的运行基线以脚本为准。x32dbg 工具已准备，但本次未取得可复核的完整交互验证记录。

## 完整人生流程探针

```sh
cargo run --locked --release -p virtual-life-integration --example complete_life -- 1 120000 1
```

参数分别是种子数量、每个种子的命令循环上限和首个种子。探针通过公开游戏命令推进，不修改游戏状态或绕过未定义规则；它会经过事件、战斗、小游戏、最终战、评价和轮回，并反复保存再恢复检查状态一致。它选择可执行的固定策略，不代表胜利策略或所有分支覆盖。报告和中途存档写入 `output/life-probes/`。达到循环上限或遇到规则阻塞会失败退出；仅报告中的 `completed: true` 确认对应种子完成。新增内容目录后应重新开始，旧内容版本的存档不会被强制改写为兼容。

三个位置参数之后可附加 `university` 或 `lost` 路线参数，也可与 `resume` 同时使用。探针公开参加高中毕业考试，读取原题库与显示选项以选择正确或错误答案进入对应路线，不注入阶段或属性。路线报告写入 `output/life-probes/<route>/`，另记录 `routeAchieved` 和 `mapIds`。

以下是 2026-10-29 在本次 Bevy 表现层重构前记录的规则核心公开命令流程结果，作为历史证据保留。它们不构成新 Bevy UI 的全流程或像素验收；新核心与新客户端应按当前代码重新运行对应探针和浏览器用例：

| 种子 | 角色 | 结果 | 命令数 | 存档恢复次数 |
|---|---|---|---|---|
| 1 | 男性 | 完成最终战、评价并进入第二次人生 | 41,887 | 2,141 |
| 4 | 女性 | 完成最终战、评价并进入第二次人生 | 37,246 | 2,282 |
| 2 | 女性 | 第 80 回合命中原算命记录 33，按已知边界保留进度并停止 | 19,026 | 1,285 |

前两条路线均经过全部六种小游戏、普通战斗、关系、任务、学生大赛和旅行事件；没有人为修改属性或跳过最终战。固定策略在高中考试选择进入社会，因此不覆盖大学与迷失阶段的完整人生路线；毕业考试分支另有核心测试。种子 2 的退出属于原始数据阻塞，不能计为完整流程通过。

2026-10-29 在当前 Rust 核心上追加运行大学和迷失路线，两份报告均为 `completed: true`、`routeAchieved: true`，经过最终战、评价和轮回：

| 路线 | 命令 | 命令数 | 存档恢复次数 | 经过阶段 |
|---|---|---|---|---|
| 大学 | `cargo run --locked --release -p virtual-life-integration --example complete_life -- 1 120000 1 university` | 49,524 | 2,469 | 2、3、4、6 |
| 迷失 | `cargo run --locked --release -p virtual-life-integration --example complete_life -- 1 120000 1 lost` | 41,361 | 2,187 | 2、3、5、6 |

对应本地报告为 `output/life-probes/university/seed-1.json` 和 `output/life-probes/lost/seed-1.json`。这补充了规则核心的路线证据，不构成 Bevy 可见界面、所有分支或原程序全画面的验收。
