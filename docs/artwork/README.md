# 美术工程与素材来源

三种画风共用光盘素材的取景、人物朝向、空间坐标和界面位置。原始图像保存在 `graphics-2d/assets/game/`，通过 `framework/data/manifest.json` 查找。本目录早期的独立插画、图集和提示词仅供追溯，现有构建不读这些文件。

| 目录 | 用途 |
|---|---|
| [reference](../../frontend/client/artwork/reference/index.json) | 八张地图的分块顺序、58 个角色目录、40 套精灵和 15 套敌人原画编号 |
| [hd](../../graphics-3d/assets/hd/index.json) | 原始资源到两倍分辨率 WebP 的映射，文件名取自源文件的 SHA-256 前 20 位 |
| [hd2d](../../graphics-2dhd/assets/stages) | 独立可编辑舞台、桌面和移动 GLB、角色与材质的无损像素图集 |
| [blender](../../graphics-3d/assets/blender) | 可编辑的角色、生物、棋盘、战斗、小游戏、菜单及装饰模型 |
| [textures](../../graphics-3d/assets/textures) | 工程内嵌的八分区材质图集原件 |
| [exported](../../graphics-3d/assets/exported) | 已应用蒙皮和关键帧的 GLB，文件名以 .mobile 结尾的版本减少环向分段 |

## 重新制作

在仓库根目录运行。需要 Git LFS 原件、项目锁定的 Rust 和 Node 工具链，以及能在后台执行 Python 的 Blender 5.3.1。游戏构建和 CI 直接读取已导出文件。

```powershell
cargo run --locked --release -p virtual-life-artwork --example reference
node frontend/client/artwork/tools/references.mjs
node graphics-3d/tools/hd.mjs
$blender = 'C:\Program Files\Blender Foundation\Blender 5.3\blender.exe'
& $blender --background --factory-startup --disable-autoexec --python-exit-code 1 --python graphics-3d/tools/build.py
& $blender --background --factory-startup --disable-autoexec --python-exit-code 1 --python graphics-3d/tools/preview.py
& $blender --background --factory-startup --disable-autoexec --python-exit-code 1 --python graphics-3d/tools/contact.py
cargo run --locked -p virtual-life-render --example motions
node tests/tools/graphics/blender/review.mjs
cargo test --locked -p virtual-life-render
```

`build.py` 会重新生成目标工程并覆盖同名导出。手动修改的工程请先另存。文件名后可加 `-- characters`、`-- creatures`、`-- maps`、`-- arenas` 或 `-- m01 w01 park play` 缩小范围。预览脚本读取已有工程，省略模型名会渲染全部动态对象。模型表及线框位于 `output/style-review/index.html`。解码中间文件在 `.cache/references/`。原画拼图与地图定位图保存在 [reference](../../frontend/client/artwork/reference/) 下。

### 阿修罗王

3D 决战和射击小游戏的 `XMA01.FLC` 共用 [night.blend](../../graphics-3d/assets/blender/creatures/night.blend)。造型参考原版精灵，由 Codex 绘制八向设定图，经 OpenRouter 将正、背、左、右四张交给腾讯混元 3D 3.6 建模。在 Blender 中按部位减面，保留眼周、发梢、手指和翼尖。两档网格共用 6 根骨骼，`Sleeve.L/R` 控制双翼。决战将原动画的 12 帧映射到 24 帧悬浮循环。

| 制作输入 | SHA-256 |
|---|---|
| 混元原始 GLB | `ee4b5e709bd1b93b62dd836021254756eae24fd5b31170b2041bde0d249fc393` |
| 近景网格，120,000 个三角面 | `64320f8cbd09ec9db5089022c4f5b99953011fd14d95a95cc72e6e90872a6fdc` |
| 轻量网格，34,000 个三角面 | `780207c82d752fd620d7b12f6747531d38ea0be3ee4e7f1eb2eb847bc4946fba` |

`night.blend` 内嵌两档 PBR 贴图。编辑时保留 `night`、`night.mobile`、`night armature` 和贴图名称。用 `build.py -- night` 从现有工程重建两档正式 GLB，或用 `export.py -- night` 生成校样。两个命令都只读源工程。[导出脚本](../../graphics-3d/tools/night.py) 将底色和自发光烘入顶点颜色，根据金属度选择游戏材质图集中的分区。横屏加载常规版，竖屏加载轻量版。

### 从手工修订的工程导出

保留已有的 `Paint` 属性、UV、节点名与骨骼结构。使用下列命令直接打开已有工程，导出常规网格并在副本上减面生成移动版。

```powershell
& $blender --background --factory-startup --disable-autoexec --python-exit-code 1 --python graphics-3d/tools/export.py -- m01 play
```

输出位于 `output/style-review/reexports/`。命令不会写回工程或覆盖正式 GLB。手工导出的移动版使用 Decimate，批量建模时则直接减少曲面分段，两者的三角形数会有差异。检查通过后可将两档文件一起放入 `graphics-3d/assets/exported/`。

## 校样和逐项对比

`preview.py` 用 Cycles 渲染动态模型的四视图。单独预览时，在命令末尾加 `-- m01 w01 skater mos15` 等名称。`contact.py` 从地图、菜单和战斗工程中提取各个共享网格，按单元格等比缩放，展示被场景遮挡的部分。两个命令都只写入校样目录。

需要前后对比时，在调整前把 `graphics-3d/assets/` 和刚生成的 `output/style-review/meshes/` 以相同目录结构保存在基线目录，例如 `.cache/pre-polish/`。调整后重新生成高清图、工程、两档模型和校样，再运行以下命令。

```powershell
pnpm build:test
& $blender --background --factory-startup --disable-autoexec --python-exit-code 1 --python graphics-3d/tools/contact.py -- .cache/pre-polish/graphics-3d/assets output/style-review/before/sets
node tests/tools/graphics/blender/review.mjs
node tests/tools/graphics/blender/compare.mjs .cache/pre-polish output/test-site
```

对比工具按文件核对新旧 SHA-256、图像尺寸、源文件别名、工程和模型数量，并将构建包中的 GLB 解压后与工作区逐字节比对。生成的 `output/style-review/compare.html` 支持查找资源和键盘切换，`refinement.json` 记录逐项结果。动态模型对比使用相同的 GLB 软件光栅器。场景对比使用相同的 Blender 相机。

仅更新 3D 时可跳过高清重建。将修改前的 `dist/assets/styles/manifest.json` 和 `output/style-review/game/` 按原路径保存到 `.cache/pre-modern/`。更新构建和浏览器截图后执行 `node tests/tools/graphics/blender/diorama-review.mjs .cache/pre-modern dist`，生成 `output/style-review/diorama.html`。该命令检查两次发布清单中全部非模型项，按可用截图对比新版与旧版的实机画面，并单独统计完全一致的 2DHD 截图。

## 2DHD 独立工程

在仓库根目录重建。可在 Blender 命令后加 `-- park set-lake` 只导出指定舞台。重新导出会覆盖同名工程，手工调整前请保留副本。

```powershell
cargo run --locked --release -p virtual-life-artwork --example cast
node graphics-2dhd/tools/pixels.mjs
& $blender --background --factory-startup --disable-autoexec --python-exit-code 1 --python graphics-2dhd/tools/hd2d.py
```

[人物源稿](../../graphics-2dhd/tools/figures.mjs) 以 40 × 48 为一个图格。每个角色有 96 格，前后斜向各 24 帧，反方向在投影时翻转。其余图格分别用于待机、转身、出招、下蹲、挥手、拿取和跳跃。拳头伸出与回收使用不同的中间姿势，首尾回到相同的防守姿势。每格的最外圈留空供边缘光采样。

[图集生成器](../../graphics-2dhd/tools/pixels.mjs) 从原始 FLC 文件头提取播放长度到 [clips.json](../../graphics-2dhd/assets/stages/clips.json)，供编译时载入。像素页为 3840 × 4064。第 2784 行起为精灵和敌人的完整待机序列，每套最多 16 帧，空余格循环填充。第 3744 行起存放材质与道具，第 3872 行起为最终战的 12 幅大图，末尾 64 行是运行时战斗动画的暂存区。行号从零开始。

运行 `node tests/tools/graphics/hd2d-animation-review.mjs`，用浏览器打开 `output/frames/index.html` 即可逐帧查看、水平翻转和对照脚点。查看器展示原始图格，游戏中的镜头、跳跃位移、场景照明和实战调色需在游戏内检查。

[道具与小游戏](../../graphics-2dhd/tools/cutouts.mjs) 使用底部的 32 像素方格。材质页左侧八格分别存亮度、高度、粗糙度，下方对应格存发光和遮蔽。图集使用无损 WebP。运行时用高度差计算微表面法线。

[舞台生成器](../../graphics-2dhd/tools/hd2d.py) 读取地标和地格测量值，按地点组装前后景、建筑和家具。[镜头配置](../../graphics-2dhd/tools/hd2d.mjs) 将事件和职业绑定到舞台，并给出时间、缩放、水平旋转、平移、焦点和曝光。这里的镜头时间以毫秒计。

## 3D 造型准则

- 2DHD 和 3D 共用 [地块浮雕](../../frontend/client/artwork/tools/board.py)。15 类轮廓参考[原版说明书第 5-5 节](../manual/temp25.htm)和光盘地图，按各地图的实际图案比例在 60 × 60 的格面上建模。朝向以起点格的 START 字样为准，横向沿菱形上顶点指向右顶点。生成时先将图标在地块平面内顺时针旋转 45°，再应用地图的宽高缩放。
- 格面和图案按地图分别取色，例如公园的游戏格为粉色，其他地图为紫色。浮雕顶面保留原色材质，侧面保留明暗变化。场景中的投影、2DHD 的昼夜光照和景深仍由各自的渲染器处理。
- 以四方向行走和对应职业头像定颜色。成人头部约占全高三分之一，保留棕发、浅金发、制服和夸张的眼睛。背面用现有发束、帽沿、包带、衣摆和披风延伸。职业共用一套基础造型，按资源编号修改服装、配件和发型。
- 地标坐标以四分之一比例的完整地图测量。建模坐标 X 向右、Z 向上、负 Y 朝前。地图工程带有打包的原图参考平面和固定正交相机。普通住宅按地图配色复用，地标按池塘、钟、摩天轮、帐篷、立柱、教堂等结构单独组装。重复实体在 GLB 中共用 mesh。地块中心按游戏的整数舍入规则计算。`board.py` 根据事件编号制作浮雕，`districts.py` 根据道路连接关系生成铺装，`stages.py` 制作菜单、战场、游乐和画框布景。地标使用手工测量坐标，外围街景根据地标与棋盘空隙补充。
- 原色和局部明暗记录在 Paint 顶点属性。Surface UV 将每个部件放入 4 × 2 图集中的一个分区，边缘保留半个纹素。Blender UV 由下到上依次为光滑表面、布料、发丝、金属、灰泥、木材、叶片和玻璃。游戏按 glTF 翻转后的纵坐标读取对应高光。发束、袖口、管线和栏杆可通过中心线和截面半径调整，移动版减少插值点和环向分段。材质是卡通漫反射加少量高光。人物使用十根骨骼，肘和膝周围有渐变权重，精灵和其他动态物件使用六根骨骼。第一段动作为第 1–25 帧，第二段为第 25–49 帧。转向由对应原动画的起止方向和帧号决定。
- 高清管线先拼接原始地图，在整图上估计局部色调和轮廓，再按原始坐标分块。大幅图像采用局部方差加权抑制色点，小图和线稿优先保留细线。透明动画在调色后重建，按帧的源矩形限制取样范围。工程未逐图手绘，也没有逐件雕刻和烘焙独立法线。尚未建模的背景、特效和动作继续使用对应的原始分层素材。
