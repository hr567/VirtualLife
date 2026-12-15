# 美术工程与素材来源

三种画风共用光盘素材的取景、人物朝向、空间坐标和界面位置。原始对象保存在 `assets/game/`，通过 `assets/manifest.json` 查找。根目录早期的独立插画、图集和提示词仅供追溯，现有构建不读这些文件。

| 目录 | 用途 |
|---|---|
| [reference](reference/index.json) | 八张地图的分块顺序、58 个角色目录、40 套精灵和 15 套敌人原画编号 |
| [hd](hd/index.json) | 原始资源到两倍分辨率 WebP 的映射，文件名取自源文件的 SHA-256 前 20 位 |
| [blender](blender) | 可编辑的角色、生物、地图、战斗和菜单局部模型 |
| [textures](textures) | 工程内嵌的八分区材质图集原件 |
| [exported](exported) | 已应用蒙皮和关键帧的 GLB，文件名以 .mobile 结尾的版本减少环向分段 |

## 重新制作

在仓库根目录运行。需要 Git LFS 原件、项目锁定的 Rust 和 Node 工具链，以及能在后台执行 Python 的 Blender 5.3.1。游戏构建和 CI 直接读取已导出文件。

```powershell
cargo run --locked --release -p virtual-life-artwork --example reference
node tools/blender/references.mjs
node tools/blender/hd.mjs
$blender = 'C:\Program Files\Blender Foundation\Blender 5.3\blender.exe'
& $blender --background --factory-startup --disable-autoexec --python-exit-code 1 --python tools/blender/build.py
& $blender --background --factory-startup --disable-autoexec --python-exit-code 1 --python tools/blender/preview.py
& $blender --background --factory-startup --disable-autoexec --python-exit-code 1 --python tools/blender/contact.py
cargo run --locked -p virtual-life-render --example motions
node tools/blender/review.mjs
cargo test --locked -p virtual-life-render
```

`build.py` 会重新生成目标工程并覆盖同名导出。手动修改的工程请先另存。文件名后可加 `-- characters`、`-- creatures`、`-- maps`、`-- arenas` 或 `-- m01 w01 park play` 缩小范围。预览脚本读取已有工程，省略模型名会渲染全部动态对象。模型表及线框位于 `output/style-review/index.html`。解码中间文件在 `.cache/references/`。原画拼图与地图定位图保存在 [reference](reference/) 下。

### 从手工修订的工程导出

保留已有的 `Paint` 属性、UV、节点名与骨骼结构。使用下列命令直接打开已有工程，导出常规网格并在副本上减面生成移动版。

```powershell
& $blender --background --factory-startup --disable-autoexec --python-exit-code 1 --python tools/blender/export.py -- m01 play
```

输出位于 `output/style-review/reexports/`。命令不会写回工程或覆盖正式 GLB。手工导出的移动版使用 Decimate，批量建模时则直接减少曲面分段，两者的三角形数会有差异。检查通过后可将两档文件一起放入 `artwork/exported/`。

## 校样和逐项对比

`preview.py` 用 Cycles 渲染动态模型的四视图。单独预览时，在命令末尾加 `-- m01 w01 skater mos15` 等名称。`contact.py` 从地图、菜单和战斗工程中提取各个共享网格，按单元格等比缩放，展示被场景遮挡的部分。两个命令都只写入校样目录。

需要前后对比时，在调整前把 `artwork/` 和刚生成的 `output/style-review/meshes/` 以相同目录结构保存在基线目录，例如 `.cache/pre-polish/`。调整后重新生成高清图、工程、两档模型和校样，再运行以下命令。

```powershell
pnpm build:test
& $blender --background --factory-startup --disable-autoexec --python-exit-code 1 --python tools/blender/contact.py -- .cache/pre-polish/artwork output/style-review/before/sets
node tools/blender/review.mjs
node tools/blender/compare.mjs .cache/pre-polish output/test-site
```

对比工具按文件核对新旧 SHA-256、图像尺寸、源文件别名、工程和模型数量，并将构建包中的 GLB 解压后与工作区逐字节比对。生成的 `output/style-review/compare.html` 支持查找资源和键盘切换，`refinement.json` 记录逐项结果。动态模型对比使用相同的 GLB 软件光栅器。场景对比使用相同的 Blender 相机。

## 造型准则

- 以四方向行走和对应职业头像定颜色。角色头部约占全高一半，保留棕发、浅金发、制服和夸张的眼睛。背面用现有发束、帽沿、包带、衣摆和披风延伸。职业共用一套基础造型，按资源编号修改服装、配件和发型。
- 地标坐标以四分之一比例的完整地图测量。建模坐标 X 向右、Z 向上、负 Y 朝前。地图工程带有打包的原图参考平面和固定正交相机。普通住宅按地图配色复用，地标按池塘、钟、摩天轮、帐篷、立柱、教堂等结构单独组装。重复实体在 GLB 中共用 mesh。地块中心按游戏的整数舍入规则计算。
- 原色和局部明暗记录在 Paint 顶点属性。Surface UV 将每个部件放入 4 × 2 图集中的一个分区，边缘保留半个纹素。Blender UV 由下到上依次为光滑表面、布料、发丝、金属、灰泥、木材、叶片和玻璃。游戏按 glTF 翻转后的纵坐标读取对应高光。发束、袖口、管线和栏杆可通过中心线和截面半径调整，移动版减少插值点和环向分段。材质是卡通漫反射加少量高光。当前以刚性分件绑定为主，六根骨骼的第一段动作为第 1–25 帧，第二段为第 25–49 帧。转向由对应原动画的起止方向和帧号决定。
- 高清管线先拼接原始地图，在整图上估计局部色调和轮廓，再按原始坐标分块。大幅图像采用局部方差加权抑制色点，小图和线稿优先保留细线。透明动画在调色后重建，按帧的源矩形限制取样范围。工程未逐图手绘，也没有逐件雕刻和烘焙独立法线。尚未建模的背景、特效和动作继续使用对应的原始分层素材。
