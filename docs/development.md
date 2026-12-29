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

pnpm wasm 使用仓库固定的 Rust 1.101.0 与 Node.js 24.24.0 生成 engine.wasm 和 engine.js。绑定通过标准 WebAssembly API 检查 cv_abi() 等于 1。变更导出签名或内存约定时同步升级两端的 ABI 号，重新生成并一起发布。修改 Rust 后重跑 pnpm dev。

## 复验

- 首次运行浏览器测试前执行 `pnpm exec playwright install chromium --only-shell`。Linux CI 加上 `--with-deps`。
- `pnpm test:js` 验证启动与重试，`pnpm test:native` 验证原生引擎，`pnpm smoke` 依次在 `/` 与 `/craftverse/` 构建并运行 Chromium。失败记录在 test-results 下。
- `pnpm check:docs` 检查公开文档、示例 Schema 和错误命名空间。示例通过静态检查不代表已能在游戏中加载。
- `pnpm format` 统一格式。`pnpm check` 包括 JS、原生 Rust、WASM 与公开资料检查。
- 可用 `CV_BASE=/craftverse/ pnpm build` 后执行 `CV_BASE=/craftverse/ pnpm preview`。深链接使用 `#/diagnostics`。浏览器检测结果仅代表当前环境。

## CI 权限

PR 和 main 使用同一组只读检查。工作流仅监听 pull_request 和 main 推送，不保留检出凭据，不传入部署密钥，不关联生产环境。第三方操作按完整提交固定，更新时复核对应标签。外部 PR 的文件与测试产物按不可信输入处理，不能直接交给发布作业执行。

## 开发产物

WASM 检查依次构建两个 base。每份通过浏览器测试的静态站点保存在独立的 site 目录，旁边的 manifest.json 记录开发版本、提交 SHA、运行 ID、base 和每个文件的 SHA-256。上传到 Actions 的开发归档保留七天。普通推送不发布 Release 或部署站点。

当前用上海日期与 dev.001 作为开发占位版本，同日构建用 SHA 和运行 ID 区分。每日原子编号将在版本管理阶段实现。本地默认显示 local-dev。复验归档时使用空的 dist/dev 目录，设置 CV_ARCHIVE=1、CV_VERSION（例如 v2026.12.29-dev.001）和 GITHUB_SHA，再运行 pnpm smoke。
