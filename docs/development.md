# 本地开发

在仓库根目录执行命令。按 .node-version 安装 Node.js 24.24.0。例如使用 fnm install 24.24.0 和 fnm use 24.24.0。此 LTS 分支满足 Vite 8 和 Wrangler 4 的运行要求。

使用 corepack pnpm 或安装 pnpm 10.34.10。在根目录运行 pnpm install --frozen-lockfile。

安装 rustup 后在根目录执行 rustup toolchain install，按 rust-toolchain.toml 安装精确版本、rustfmt、Clippy 和 WASM 目标。

## 根目录命令

| 命令         | 用途                 |
| ------------ | -------------------- |
| `pnpm dev`   | 启动客户端开发服务器 |
| `pnpm build` | 构建原生目标和客户端 |
| `pnpm check` | 执行静态检查         |
| `pnpm test`  | 运行测试             |

提交 Cargo.lock 和 pnpm-lock.yaml。构建输出、生成的绑定和本地凭据不进仓库。

## 浏览器接口

pnpm wasm 使用仓库固定的 Rust 1.101.0 与 Node.js 24.24.0 生成 engine.wasm 和 engine.js。绑定通过标准 WebAssembly API 检查 cv_abi() 等于 4。变更导出签名或内存约定时同步升级两端的 ABI 号，重新生成并一起发布。修改 Rust 后重跑 pnpm dev。

## 复验

- 首次运行浏览器测试前执行 `pnpm exec playwright install chromium --only-shell`。Linux CI 加上 `--with-deps`。
- `pnpm test:js` 验证启动与重试，`pnpm test:native` 验证原生引擎，`pnpm smoke` 依次在 `/` 与 `/craftverse/` 构建并运行 Chromium。失败记录在 test-results 下。
- `pnpm check:docs` 检查公开文档、示例 Schema 和错误命名空间。示例通过静态检查不代表已能在游戏中加载。
- `pnpm format` 统一格式。`pnpm check` 包括 JS、原生 Rust、WASM 与公开资料检查。
- 可用 `CV_BASE=/craftverse/ pnpm build` 后执行 `CV_BASE=/craftverse/ pnpm preview`。深链接使用 `#/diagnostics`。浏览器检测结果仅代表当前环境。

## CI 权限

PR 和 main 使用同一组只读检查。CI 工作流仅监听 pull_request 和 main 推送，不保留检出凭据，不传入部署密钥，不关联生产环境。第三方操作按完整提交固定，更新时复核对应标签。外部 PR 的文件与测试产物按不可信输入处理，不能直接交给发布作业执行。单独的[正式发布流程](rehearsal.md#正式发布)由维护者在 main 手动触发，重新构建两个镜像和一个 Mod SDK 压缩包。

## 开发产物

WASM 检查依次构建两个 base。每份通过浏览器测试的静态站点保存在独立的 site 目录，旁边的 manifest.json 记录开发版本、提交 SHA、运行 ID、base 和每个文件的 SHA-256。上传到 Actions 的开发归档保留七天。普通推送不发布 Release 或部署站点。

每日按上海时间从 001 编号。本地用 .cv-builds 独占创建计数文件，CI 根据同一工作流不可变的运行序号与首次创建日计算当天序号，历史断档或超过 999 次时停止。Actions 仅补充运行历史读取权限。复验归档时使用空的 dist/dev 目录，设置 CV_ARCHIVE=1、CV_VERSION（例如 v2026.12.29-dev.001）和 GITHUB_SHA，再运行 pnpm smoke。

## Pages 隔离演练

安装上述工具链和 Chromium 后，在仓库根目录执行 `pnpm test:pages`。CI 的 rehearsal 作业通过 `pnpm test:matrix` 覆盖同一演练。它用当前提交和三个示例版本重新构建根路径客户端，在本机回环地址启动独立站点。构建目录为 `dist/pages/`，运行期间会重新生成客户端 WASM，请与本地开发服务器错开执行。无需 Cloudflare 账号。

- 计划采用 [Pages Direct Upload](https://developers.cloudflare.com/pages/get-started/direct-upload/)，不连接 Git 自动构建。项目名待定，生产域名计划使用 `craftverse.mossy.social`，预览使用独立地址。main 推送只能生成预览，其他分支和 PR 不调用部署接口。仅已发布、非草稿、非预发布且通过产物核验的日期版本能切换生产站。
- 演练用固定假值测试部署参数。将来由受保护的部署环境单独提供 `PAGES_PROJECT`、`CLOUDFLARE_ACCOUNT_ID` 和限目标账号 Pages 编辑权限的 `CLOUDFLARE_API_TOKEN`。构建、PR 和浏览器验证均不需要令牌。缺项时只报参数名。
- 入口和版本清单要求重新验证，带内容指纹的资源长期缓存。匿名请求逐个比对摘要，Chromium 检查 WASM 版本及 Worker 回应，再刷新测量浏览器缓存。冷启动从打开诊断页计至探针就绪，含浏览器自动化开销。
- 演练依次发布旧版、生成预览、检查旧版未变、发布新版、回退到旧版。进程内记录已发布标签，重复事件不会撤销回退。只有本地 HTTP 和浏览器是真实运行，发布事件、已核验标记、部署历史及缓存头解析由样本模拟。正式接入时须使用受信清单、跨运行的部署记录和并发控制，并在 Pages 上复测缓存和回退。

## 断网复验受信模组

先运行 `pnpm test:packages` 生成夹具构建。保留该构建，执行 `CV_OFFLINE=1 CV_GAME_CONFIG=tests/fixtures/games.json pnpm exec playwright test tests/packages.spec.js --workers=1`。使用本机 Edge 时加 `CV_EDGE=1`。每个用例先等离线资源安装完成，再切断浏览器网络，选择配置、创建世界并执行操作。无需独立游戏服。

| 配置              | 检查范围                                         |
| ----------------- | ------------------------------------------------ |
| bay、reverse      | 附加包合成、放置、碰撞、读档和依赖拒绝           |
| coast             | 替代根包、交互、物品、面板、声音、输入授权与存档 |
| shoal             | 工具等级、耐久、采集、装备和重载                 |
| dune、duneReverse | 独立根包上的世界生成扩展、编辑、包锁和重开       |
| mist、mistReverse | 官方根包上的生存扩展、采集、包锁和重开           |

这些包来自构建时的受信目录。流程没有安装玩家提供的文件。完成后运行无 `CV_GAME_CONFIG` 的 `pnpm build`，恢复常规构建。
