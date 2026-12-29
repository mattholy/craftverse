# 本地开发

在仓库根目录执行命令。按 .node-version 安装 Node.js 24.24.0。例如使用 fnm install 24.24.0 和 fnm use 24.24.0。此 LTS 分支满足 Vite 8 和 Wrangler 4 的运行要求。

使用 corepack pnpm 或安装 pnpm 10.34.10。在根目录运行 pnpm install --frozen-lockfile。

安装 rustup 后在根目录执行 rustup show active-toolchain，按 rust-toolchain.toml 安装精确版本、rustfmt、Clippy 和 WASM 目标。
