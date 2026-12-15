# 画风素材与来源

`menu.png` 使用内置 imagegen，以本仓库主菜单截图为构图参考生成。文字和按钮在运行时按原热区绘制。

## 主菜单生成提示词

Use the supplied game screenshot as composition and character reference. Create a beautiful hand-painted high definition remaster of the entire BACKGROUND ART ONLY for a nostalgic, bright 1999 Chinese life-simulation video game main menu. Landscape 4:3 edge to edge scene, no UI, NO TEXT anywhere. Faithfully redraw the sunny school lane with its cream-colored curved roof, pale blue windows, red brick columns and glass doors receding along the right, Dutch-free perspective, deep blue sky, late summer white clouds, long dappled shadows, green maple foliage top left with sparkling sun flare. Keep that same small chibi schoolboy in the LOWER LEFT (head at x=25%, y=58%, feet at y=95%), sandy blond glossy bowl cut and black headband, red shirt, small dark shorts, gloves, green socks and red-toed shoes, in profile running LEFT. Preserve his cute proportions. Add intricate clean highlights to eyes and hair, beautifully resolved leaves and stone paving. Warm saturated colors, soft animation cel shading, clean confident outlines, crisp, luminous Japanese 1990s console game key art with modern detail and beautiful color separation. The center area (37%-63% horizontally) will have four menu buttons drawn by the game so paint only continuous unobtrusive background there. Remove all menu panels, lettering, pointer, borders, title and logo. Render a complete game backdrop, not a mockup.

## 公园生成提示词

`park.png` 使用内置 imagegen，参考仓库中的九幅公园地形拼接图，独立绘制环境。事件落点、动作和标记由程序叠加。

Redraw this entire 4:3 isometric toy park game map as an exquisite high-definition 2D hand-illustrated, sunny nostalgic life simulator JRPG map background. Render the flat full map occupying every inch of image as in source, orthographic, NO SKY, NO UI, NO BORDER, NO TEXT or letters or logos. IMPORTANT this is only the landscape layer, so REMOVE COMPLETELY the central board of colorful event cards and all icons and the pool at center, the signs, yellow hoops, trucks, toys on wheels, miniature fences and balloons. There must be a spacious, beautiful, empty grassy clearing filling central 55% of frame all the way from x 23%-78%, y 28%-74%. Soft subtle green grass detail in the clearing, clovers, tiny clusters of wildflowers, painterly dappled light under scattered white clouds, banks of miniature daisies and little stones. All objects, bright slate-gray paved paths and buildings only AROUND the perimeter. Keep the dark charcoal tiled diagonal pathways outside of the clearing, preserve whimsical pastel toy houses with yellow and turquoise roofs near edges EXACTLY like source, small fruit juice stand, colorful jungle gym and helter-skelter at bottom, little mushroom houses and ice cream stalls on edges. Add beautifully detailed lollipop-like leafy trees and flower beds along the outer edges. Vibrant rich golden light, highlights from top left, short painterly cast shadows, deep greens and warm yellows. Highly detailed handcrafted 2D cell shaded animation art, a faithful visual remaster of a 1999 Chinese PC game. No game pieces, icons or text, game engine overlays them. Landscape 4:3.

## 普通战斗

`arenas.png` 使用内置 imagegen，参考仓库 9 张普通战斗背景按规则表顺序排列的拼图。原始角色、战斗特效和指令在各自的动画帧中单独叠加。

Paint a premium illustrated game background atlas for this supplied game. Use only the FIRST THREE ROWS of the provided reference sheet. Output a landscape 4:3 complete image with exactly THREE rows by THREE columns of equal rectangular paintings perfectly edge-to-edge. No gutters, no dividers, no borders, no text. Ignore the bottom two rows of the input entirely. Each cell must be an intact separate orthographic, isometric, near-overhead JRPG battle arena, viewed looking steeply down at the ground. Each has OPEN and EMPTY center for fighters added later. High detail bright nostalgic 1990s anime adventure background art. Hand-painted stone, textured wood, fine leaf clusters and golden sunlight, deep cool blue dappled shadows cast by unseen trees, afternoon glow, vivid colors and delicate ink lines. No UI, no people, no characters, no vehicles, no lettering. Preserve the original nine compositions and order.
Top row left a diagonal grey road through a village of white European stucco shops with striped awnings and a mailbox, middle a diagonal tan dirt path beside a wooden fence and grove of trees, right a modern grey asphalt street with crosswalk and traffic signal at far left.
Middle row left an elegant tan checker marble floor with potted ferns at edges and brass railing, middle a dark blue evening crosswalk between a garden and small guard booth, right a straight wide grey paved avenue flanked by tiled borders and park railings with streetlamps.
Bottom row left sunlit sandy sandstone riverside with steep banks and turquoise water at bottom left corner, middle rugged ochre canyon floor with deep caverns on both sides, right ancient white stone ruin courtyard with steps, broken columns and alabaster stones.
Precise regular mosaic of nine individual game backgrounds. Each cell spans exactly 1/3 width and 1/3 height. High resolution.

## 小游戏场地

`boards.png` 使用内置 imagegen，按五物追踪、拳击、捕鱼和钻木取火的原始底图排列。游戏继续绘制场内角色、反馈和计分。

Redraw this 2x2 atlas of 4 separate landscape game background paintings in high definition. Match layout exactly. Landscape ratio 1.29:1 with borders at exactly the midpoint horizontally and vertically, no dividers, no gutters, no lettering or UI or characters. Each painting must retain the same perspective, horizon and major object positions. A professional nostalgic cel animation art director's crisp lovingly detailed background paintings in gouache, bright color separation, delicate ink detailing on foliage, nuanced lighting and soft billowing clouds. Upper left: light sky and distant green mountains, bright sunlit level grassy clearing perfectly empty in the middle (we will place sprites on it later), tiny wildflowers at the bottom right. Upper right: symmetrical white neoclassical mansion under a blue sky and clouds, with wrought iron gate at mid height, spacious unoccupied gray-paved driveway in the lower half with short hedges only at the sides. Lower left: clear blue shallow pool centered between mossy emerald green hills, woodland forest, reeds in the lower right corner, sparkling white highlights on water. Lower right: a deep midnight-blue forest clearing, tree trunk on left, enchanting blue moonlight and a few fireflies. CRITICAL retain the small oblong heap of dry logs in the lower left of this night painting (centered at local x=30%,y=78%, size 30% wide and 12% high) and a cut stump to the right (local x=67%,y=67%). No flames, no fire lit, exactly the same composition. Do not let anything extend into adjacent quadrants.

## 三维场景

Rust 模型与地图生成器在 [virtual-life-artwork](../crates/virtual-life-artwork/src/main.rs)，以逻辑像素为单位，Y 轴向上。布置过程不消耗游戏随机数。

运行 `node tools/build-graphics.mjs` 可单独在 `.cache/styles` 生成供浏览器校验和加载的画质包。

## 新增图集与道具

校园、旅行、场所和舞台图集由内置 imagegen 生成，详见[提示词](prompts.md)。catalog.json 记录文件、列数、行数和格子序号。[themes.json](themes.json) 按素材文件和职业配置故事地点、图集格子和道具。事件与结局新增的 6 张图集和完整提示词见[故事场景原画](story-prompts.md)，立体前景和位置由 [story.rs](../crates/virtual-life-artwork/src/story.rs) 生成。keepsakes.svg 是手工绘制的十二格道具，构建后按需读取。
