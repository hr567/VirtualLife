# 维护、发布与回滚

## 兼容性决策

| 约束 | 设计依据 | 变更时要复核的证据 |
|---|---|---|
| 核心规则和共享随机流由 Rust 管理 | 同一次输入、悬停和暂停会影响后续帧 | 原程序样本、固定种子路线、活动时钟与恢复测试 |
| 三个画风入口共享原逻辑坐标和存档 | 同一页面的画风固定，资源失败期间暂停游戏 | 原版像素、入口直达与离线刷新、原地重试、缩放和无 GPU 提示 |
| 八槽和旧档迁移分开 | 必须能读取旧数据，并保护已确认的记录版本 | [存档约定](../architecture/storage.md)、冲突和故障导出测试 |
| 启动资源与可选资源分开 | 说明书图片或增强包暂时不可用时仍能安装应用壳 | 断网重启、缓存缺失、两页等待更新测试 |

启动预算按原始文件大小计算。所有 WASM 合计最多 48 MiB，应用壳合计最多 64 MiB。2026-12-14 正式站点实测约 44.42 MiB 和 58.26 MiB，测试版约 44.57 MiB 和 58.41 MiB，预算涵盖两种构建。构建检查还拒绝重复项及误入应用壳的说明书、画质包和光盘对象。调整阈值时记录实测变化和原因。

## 首次配置

推送到 `main` 会运行 [CI](../../.github/workflows/ci.yml)。当前提交通过后，独立的[部署工作流](../../.github/workflows/deploy.yml)自动发布到生产环境。部署使用与 CI 相同的提交及其锁文件。正式和预览环境共用客户端和内容包，各自使用独立的 Worker 配置。

| 部署目标 | GitHub Environment | Worker | 私有 R2 桶 | 访问地址 |
|---|---|---|---|---|
| `production` | `cloudflare-production` | `virtual-life` | `virtual-life-assets` | `https://virtual-life.app/` |
| `preview` | `cloudflare-preview` | `virtual-life-preview` | `virtual-life-preview-assets` | 账号下的预览 Worker `workers.dev` 地址 |

1. 在 Cloudflare 确认同名私有桶已存在，正式环境已接入域名。预览可选，使用前先启用账号的 `workers.dev` 子域名并准备独立的预览桶。
2. 在 GitHub 仓库的 **Settings → Environments** 创建需要的环境。部署分支选择 **Selected branches and tags**，仅允许分支 `main`，不要添加同名标签规则。按需为生产启用审批。建议在主分支规则里要求唯一的 `build` 检查，禁止强制推送和删除分支。
3. 在每个环境的 **Environment secrets** 中分别保存 `CLOUDFLARE_ACCOUNT_ID` 和 `CLOUDFLARE_API_TOKEN`。令牌应限定目标账号及适用的区域，允许查询和部署对应 Worker、读取版本、列举和写入目标 R2 对象。正式环境还需要自定义域名操作权限，预览需要查询账号子域名。不要把生产凭据放入仓库文件、普通变量或 PR 工作流。
4. 在仓库目录中使用已登录且能查看环境配置的 GitHub CLI 运行下列只读检查。检查只读取环境、分支策略和密钥名称。实际令牌权限、桶和域名仍须在首次部署时核对。

```sh
pnpm check:deploy-env
pnpm check:deploy-env preview
```

环境缺失时，检查工具会根据[环境模板](../../.github/cloudflare-environment.json)打印对应的 GitHub CLI 配置命令，不会执行写入。仅在首次创建时使用这些命令，避免覆盖现有保护规则。确认仓库和分支规则后再按提示交互输入密钥。环境已存在时，在 Settings 中补齐缺失的配置并重跑检查。

## 从提交到发布

1. 等待当前 `main` 提交的 **Verify Virtual Life** 成功。只有 `push` 到 `main` 的 CI 会封装 `candidate-<完整 SHA>`，保留 7 天。候选包在准备阶段生成，只有整次运行通过才具备发布资格。PR 验证的是合并测试提交，PR 产物不能用于部署。
2. **Deploy verified Virtual Life** 收到 `workflow_run` 完成事件后，只有本仓库当前 `main` 的成功推送运行会自动发布到 `production`。自动发布严格绑定触发它的 CI 运行编号和提交。PR、失败、取消及过期提交均不能进入发布任务。重新执行该提交的 CI 并成功也会触发生产发布，回滚后尤其要注意。
3. 预览或重试发布时，在 **Actions → Deploy verified Virtual Life → Run workflow** 选择 `main` 和 `preview` 或 `production`，留空 `previous_version`。手动发布按提交号查找合格的 CI。两种触发方式均核对事件、分支、来源仓库及产物归属，按 ID 下载后先校验 GitHub 记录的 ZIP SHA-256，再解包并核对提交和运行编号。仅恢复目标环境的预构建 Worker，重新校验域名、桶、静态文件、WASM 和全部资源响应。发布任务不执行编译、打包或完整回归。
4. R2 使用[兼容 S3 的对象接口](https://developers.cloudflare.com/r2/platform/troubleshooting/#object-level-api-tokens-fail-against-the-rest-api)，以保留单桶权限。脚本验证令牌状态，按 [Cloudflare 的说明](https://developers.cloudflare.com/r2/api/tokens/)用令牌 ID 和令牌值的 SHA-256 生成 S3 凭据。凭据仅传给 Ubuntu 运行器自带的 AWS CLI 子进程，无需额外配置密钥。内容寻址的包在长度与单段 ETag 均匹配时跳过上传。新上传带有 Content-MD5 并核对返回的 ETag。列举、写入或校验失败都会阻止切换。上传完成后再次核对生产或预览的当前版本和 GitHub `main`，随后执行 `cf deploy --prebuilt`。若分支或线上版本在上传期间发生变化，工作流停止切换。
5. `publish` 保存 `deployment-*` 归档，其中包含前后 Worker 版本、来源提交、CI 运行及候选包摘要。普通发布还会保存从候选包提取的验证清单。独立的 `verify` 作业按归档 ID 读取该记录，无需 Cloudflare 密钥。它访问目标站点的公开地址，核对首页脚本、Service Worker、应用壳、所有脚本及完整 WASM 的 SHA-256、WASM 分段读取和两类 R2 样本，再用 Chromium 确认启动、设置、测试接口隔离及离线重启。可在任务摘要查看线上 Service Worker 构建号。

## 故障与回滚

- CI 仍在运行、失败、候选过期或已删除时，部署会停止。先等待、修复或在原 `main` 推送运行上重新执行 CI。手动重跑时，若上次已成功且候选仍有效，会复用原产物。失败任务依赖的中间产物保留 1 天，过期后需要重新执行完整 CI。如果准备作业在候选包上传完成前失败，重试该作业会重新构建。
- 仅 `verify` 失败时，先核对线上版本仍与发布记录一致，排查日志中的资源路径、HTTP 状态和浏览器错误。通过 **Re-run failed jobs** 单独重试验证，不会重复写入 R2 或再次切换流量。重新运行整个部署工作流会再次发布。
- 在线验收失败时，新 Worker 可能已在接收流量。先查看发布摘要、Cloudflare 当前版本和上一版本所需的 R2 包。工作流不会自动回滚。需要回退时，在相同部署工作流选择 `rollback-production`，在 `previous_version` 填写上次部署前的 Worker 版本 UUID。仅接受紧邻当前的上一个不同版本，两个部署都必须是单版本 100% 流量。首次发布尚无历史版本时不能回退。
- 回滚通过 Cloudflare 重新激活历史 Worker，不需要历史候选包。完成后检查入口、Service Worker 和 WASM，手动复核历史版本的菜单、存档和资源。回滚不会恢复 R2 对象或修改本地存档。关闭站点全部旧标签页后再复验，涉及存档格式变更时先备份并确认向后兼容。
- 版本记录和发布包清单申请保留 90 天，受仓库保留策略限制。清理 R2 前应合并在用及保留版本的包名集合。不要对整个内容桶按对象年龄自动过期。

## 来源与分发范围

| 内容 | 核对入口 |
|---|---|
| 光盘素材、规则、衍生媒体 | [资源说明](../reference/resources.md)、`framework/data/manifest.json` |
| 说明书与原图 | `docs/manual/provenance.json` |
| 新绘素材与增强资源 | [美术目录](../artwork/README.md)、[画面说明](../graphics/graphics.md) |
| 字库、第三方库与工具 | 字库目录的来源和许可证、[锁定版本](dependencies.md)及各依赖随附许可 |

校验摘要只证明字节一致。项目代码、原始素材、字体和第三方依赖的许可需分别核对。这里不为未知来源补写授权声明。
