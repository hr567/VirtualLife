# 游戏说明书与 AI 图鉴

[站点源码](../site/)使用 VitePress，项目路径为 `/VirtualLife/`。说明书和图鉴的发布与游戏运行时相互独立。安装项目锁定的 Node.js 与 pnpm 后，在仓库根目录执行以下命令。

```sh
pnpm install --frozen-lockfile
pnpm --dir docs/site install --frozen-lockfile --ignore-scripts
pnpm gallery:inventory
pnpm docs:build
pnpm docs:verify
pnpm exec playwright install chromium
pnpm docs:test
pnpm docs:preview
```

本地编辑可用 `pnpm docs:dev`。测试会在回环地址使用 4279 端口并将截图写入 `output/handbook/`。在浏览器中检查桌面和手机宽度下的目录、中文搜索、表格、图片放大、图鉴筛选和八视图切换。

## 原版资料

- 以 [光盘文件清单](../manual/provenance.json) 为依据，按 GB2312 解码 34 个 HTML 文件。保留原文、插图顺序、表格以及章节跳转。原始文件逐字节复制到站点的 `original/`。章节标题由 [chapters.json](../site/data/chapters.json) 管理。
- 图片附录列出说明书全部 235 张图片，单列 2 张原页未引用的图片。游戏内帮助读取 `framework/data/catalog/native-shell.json`，共 24 项。
- 生成的 Markdown、原文件副本和构建结果均不提交。构建后检查原文件 SHA-256、逐章正文、图片顺序、子路径链接和体积。AI 作品仅在首页、图鉴与美术档案中展示。

## 资源清单

[清单脚本](../site/tools/inventory.mjs) 按游戏资源编号归并相同对象的动画、重复摆放与别名。包括人物职业、怪物首领、神祇各阶段、地标、小游戏道具、住宅家具、战斗装备、背包及参数道具、交往与比赛角色、战斗道具和场景物件。棋盘地格、完整场景、界面图层与特效不作为独立建模对象。

清单首版含 427 项。前 339 项与原先的资源盘点对应，另收录战斗卡片和魔瓶、比赛对手及场景物件。原始帧优先取自光盘或安装文件，地标用现有项目模型预览，剧情场景参考取自美术档案中对应画格。仅有工程定义时保留来源路径。原版素材只在资源更新时需要重新提取，普通站点构建使用已提交的 WebP，无需 LFS 或 Blender。

```sh
cargo run --locked --release -p virtual-life-artwork --example reference
pnpm gallery:inventory --extract
```

## 八视图批次

首批有 m27、w27、mos15、night、1dl、wheel、chapel 和 vad02。后续每批至多十项。下面以本地目录 `output/gallery/source` 和批次 `art-003` 举例。

1. 运行 `pnpm gallery:queue output/gallery/source`。读取 `output/gallery/queue.json` 中按顺序列出的对象、参考图、八个角度提示词、文件路径及已有图片。可在目录后传入一组资源 ID。队列仅准备任务，站点构建和 CI 都不会调用图像服务。
2. 用 Codex 内置图像生成能力逐项查看原始资料，先制作正视图，再以正视图为共同参考逐张生成其余方向。每个对象一个目录，正、后、左、右、顶、底、左前、右前依次采用 `front.png`、`back.png`、`left.png`、`right.png`、`top.png`、`bottom.png`、`left_front.png`、`right_front.png`。可附 `concept.png`。左右按对象自身方向，左视图正面朝画面左边。顶视图前缘朝下，底视图前缘朝上。目标 2048 × 2048，保留生成时的原生分辨率。
3. 运行 `pnpm gallery:package output/gallery/source art-003`，写入站点预览、[批次元数据](../site/data/editions.json) 和 `output/gallery/art-003/` 下各资源原图包及校验清单。每包包含各方向原图、四列两行汇总图和带 SHA-256 的 JSON。原图包存放在 GitHub Releases，仓库只收录压缩预览和元数据。
4. 对照汇总图和原图检查身份、配色、服饰、朝向、透视、裁切、重复画面和底面。对不合格的方向重新生成并重新打包。通过后在 [review.json](../site/data/review.json) 按编号记录 `state` 为「已验收」、`version` 和包的 `sha256`。尚未通过的条目标为「待验收」或「需重做」。已发布的批次使用新版本修订。
5. 运行 `pnpm gallery:verify`。在仓库中建立同名 Release 草稿，例如 `gh release create art-003 --draft --latest=false --title '虚拟人生 · AI 八视图 003' --notes '本批次的资源列表和校图说明'`。已有草稿可直接复用。运行 `pnpm gallery:release art-003` 上传缺少的附件，核对本地文件及 GitHub 返回的摘要，发布草稿并将记录更新为「已发布」。该命令需要 GitHub Releases 写入权限和对 uploads.github.com 的访问。下载入口只对已发布条目开放。
6. 重新构建、校验并提交数据、预览和审核记录。保留原图包及工作目录，确认附件可用后再归档。若需要回退，恢复对应版本的清单、预览和审核记录，再由站点工作流发布。

## GitHub Pages

仓库管理员首次在 [Pages 设置](https://github.com/hr567/VirtualLife/settings/pages) 的 Build and deployment 中选择 GitHub Actions。文档工作流 `Virtual Life handbook` 在拉取请求中只构建和测试。合并到 main 后将 `docs/site/.vitepress/dist` 作为 Pages 工件部署。也可在 Actions 手动运行该工作流。发布路径为 `https://hr567.github.io/VirtualLife/`。发布后检查首页、原版页跳转、图鉴、原图包与 SHA-256。
