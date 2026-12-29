# 本地开发

在仓库根目录执行命令。按 .node-version 安装 Node.js 24.24.0。例如使用 fnm install 24.24.0 和 fnm use 24.24.0。此 LTS 分支满足 Vite 8 和 Wrangler 4 的运行要求。

使用 corepack pnpm 或安装 pnpm 10.34.10。在根目录运行 pnpm install --frozen-lockfile。

安装 rustup 后在根目录执行 rustup show active-toolchain，按 rust-toolchain.toml 安装精确版本、rustfmt、Clippy 和 WASM 目标。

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
