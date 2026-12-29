<div align="center">

<a href="https://github.com/mattholy/craftverse">
  <img src="docs/assets/readme-banner-3d.png" alt="Craftverse · 夕阳下的体素山谷" width="100%" />
</a>

<br />

[![CI](https://github.com/mattholy/craftverse/actions/workflows/ci.yml/badge.svg)](https://github.com/mattholy/craftverse/actions/workflows/ci.yml)
[![Node.js](https://img.shields.io/badge/Node.js-24.24.0-339933?logo=nodedotjs&logoColor=white)](https://nodejs.org/)
[![pnpm](https://img.shields.io/badge/pnpm-10.34.10-F69220?logo=pnpm&logoColor=white)](https://pnpm.io/)
[![Rust](https://img.shields.io/badge/Rust-1.101.0-DEA584?logo=rust&logoColor=black)](https://www.rust-lang.org/)
[![WASM](https://img.shields.io/badge/WebAssembly-WASM-654FF0?logo=webassembly&logoColor=white)](https://webassembly.org/)
[![Vue 3](https://img.shields.io/badge/Vue-3-42b883?logo=vuedotjs&logoColor=white)](https://vuejs.org/)
[![Vite](https://img.shields.io/badge/Vite-8-646CFF?logo=vite&logoColor=white)](https://vite.dev/)

![status](https://img.shields.io/badge/status-early%20development-F59E0B?style=for-the-badge)
![world](https://img.shields.io/badge/world-not%20yet%20playable-94A3B8?style=for-the-badge)
![mods](https://img.shields.io/badge/mods-static%20validation-22C55E?style=for-the-badge)
[![license](https://img.shields.io/badge/license-MITNC--1.1-red?style=for-the-badge)](LICENSE)

**Rust + WASM 驱动的浏览器体素沙盒与可复用引擎 —— 更高效率、更大世界、更远视距**
_无需安装，打开网页即可探索、建造、联机与创作 Mod —— 从第一块方块开始。_

[快速开始](#-运行指南) · [开发指南](#-开发指南) · [项目结构](#项目结构) · [Mod 创作](mod_sdk/README.md) · [公开文档](docs/README.md)

</div>

---

## 🌌 简介

**Craftverse** 是一个源码开放的浏览器体素沙盒项目，目标是把「可玩的方块世界」和「可复用的引擎」放在同一套清晰的边界里：

| 能力              | 愿景                                                                                    |
| ----------------- | --------------------------------------------------------------------------------------- |
| 🧊 **体素世界**   | 浏览器内生成、探索与建造；引擎比 Java 版更高效，原生 4000+ 格世界高度、数十公里渲染距离 |
| ⚙️ **可复用引擎** | Rust + WASM 的模拟 / 渲染 / 存储核心，可独立演进                                        |
| 👥 **多人联机**   | 房间协作与独立服务器两种联机形态                                                        |
| 🧩 **Mod 生态**   | 纯数据扩展、资源包、光影包与整合包                                                      |
| 🔒 **可携带身份** | 加密身份包，跨设备恢复同一玩家进度                                                      |

### 当前进度

> 项目处于 **早期开发** 阶段。浏览器外壳、Rust WASM 探针与无窗口原生探针已可运行；Mod 格式草案可做静态校验。**尚未实现可玩世界。**

```text
┌──────────────────────────────────────────────────────────┐
│  ✅ 浏览器客户端外壳 / 启动与诊断页                         │
│  ✅ WASM 引擎探针（cv_abi = 1）与原生探针                   │
│  ✅ Mod 纯数据示例 + JSON Schema 静态校验                   │
│  ✅ 静态检查 / 测试 / CI / 开发产物归档                      │
│  🚧 世界生成、渲染管线、Mod 游戏内加载、联机服务             │
└──────────────────────────────────────────────────────────┘
```

### 项目结构

| 入口                                    | 面向谁       | 内容                         |
| --------------------------------------- | ------------ | ---------------------------- |
| [game/](game/README.md)                 | 游戏开发者   | 游戏客户端与官方玩法         |
| [game/engine/](game/engine/README.md)   | 引擎开发者   | Rust 体素引擎（wgpu / WASM） |
| [game/content/](game/content/README.md) | 内容开发者   | 世界模板、维度和群系采样     |
| [server/](server/README.md)             | 服务端与服主 | 独立 Rust 多人服务端         |
| [mod_sdk/](mod_sdk/README.md)           | 第三方作者   | Mod 格式、示例与编程助手指引 |
| [docs/](docs/README.md)                 | 玩家与开发者 | 公开指南与架构说明           |

---

## 🚀 运行指南

### 推荐：使用 Release 中的 Docker 镜像

**普通玩家与服主请优先使用官方 Docker 镜像**，无需在本机安装 Node.js、pnpm 或 Rust 工具链。镜像随 [GitHub Release](https://github.com/mattholy/craftverse/releases) 一并发布，推荐从 Release 正文复制完整拉取命令与不可变 digest。

| 镜像                                        | 用途                                                            |
| ------------------------------------------- | --------------------------------------------------------------- |
| `ghcr.io/mattholy/craftverse-client:<版本>` | 网页游戏客户端：WASM、Worker 与基础资源，浏览器打开即可进入单机 |
| `ghcr.io/mattholy/craftverse-server:<版本>` | 无界面多人服务端：世界保存在挂载卷，重建容器后存档仍在          |

#### 启动客户端（单机）

```bash
# 将 <版本> 换成 Release 中的完整版本号（如 v2026.12.09）
docker pull ghcr.io/mattholy/craftverse-client:<版本>

docker run --rm -p 8080:80 ghcr.io/mattholy/craftverse-client:<版本>
# 浏览器打开 http://localhost:8080
```

#### 启动多人服务端

```bash
docker volume create craftverse-worlds

docker run -d --name craftverse-server \
  -p 25565:25565 \
  -v craftverse-worlds:/data \
  ghcr.io/mattholy/craftverse-server:<版本>
```

- 端口、数据目录与启动参数 **以对应版本的 [Release 说明](https://github.com/mattholy/craftverse/releases) 为准**（示例中的 `8080` / `25565` / `/data` 仅作演示）。
- 生产或长期运行请使用 Release 给出的 **digest**（`ghcr.io/...@sha256:...`），避免漂移。
- 拉取报错时先确认版本号存在，并按 GHCR 要求处理匿名拉取限流或登录。

#### 发布物一览

正式 Release 还会附带 Mod SDK 压缩包，以及 Linux / Windows / macOS 原生服务端包。

### 备选：从源码运行（开发者）

仅当你需要改代码、跑测试或提交 PR 时使用此路径。

#### 环境要求

| 工具                               | 版本                     | 说明                                                          |
| ---------------------------------- | ------------------------ | ------------------------------------------------------------- |
| [Node.js](https://nodejs.org/)     | **24.24.0**              | 见 [`.node-version`](.node-version)，满足 Vite 8 / Wrangler 4 |
| [pnpm](https://pnpm.io/)           | **10.34.10**             | 可用 `corepack enable` 启用                                   |
| [Rust](https://www.rust-lang.org/) | **1.101.0**              | 按 [`rust-toolchain.toml`](rust-toolchain.toml) 自动安装      |
| rustup 目标                        | `wasm32-unknown-unknown` | 工具链文件已声明                                              |

#### 一键安装

```bash
# 1. 安装 Node.js 24.24.0（示例：fnm）
fnm install 24.24.0 && fnm use 24.24.0

# 2. 启用 pnpm
corepack enable

# 3. 安装 JS 依赖
pnpm install --frozen-lockfile

# 4. 安装 Rust 工具链（含 rustfmt / Clippy / WASM 目标）
rustup toolchain install
```

#### 启动与构建

```bash
# 启动客户端开发服务器（会先生成 WASM 绑定）
pnpm dev

# 完整构建：原生目标 + WASM + 浏览器客户端
pnpm build

# 本地预览构建产物
pnpm preview
```

> 浏览器深链接诊断页：`/#/diagnostics`  
> 子路径部署可使用 `CV_BASE=/craftverse/ pnpm build` 后 `CV_BASE=/craftverse/ pnpm preview`。

#### 常用命令

| 命令          | 用途                                 |
| ------------- | ------------------------------------ |
| `pnpm dev`    | 启动客户端开发服务器                 |
| `pnpm build`  | 构建原生目标和客户端                 |
| `pnpm check`  | JS / Rust / WASM / 文档 静态检查     |
| `pnpm test`   | 运行测试（JS + 原生 + 冒烟）         |
| `pnpm format` | 统一 Prettier 与 rustfmt 格式        |
| `pnpm wasm`   | 重新生成 `engine.wasm` / `engine.js` |

### 想先做一块方块？

无需先构建完整游戏，从 **Mod 开发快速入门** 开始：

```bash
# 静态校验纯数据 Mod 示例（不含游戏内加载）
pnpm check:docs
```

👉 详细步骤见 [mod_sdk/README.md](mod_sdk/README.md)

---

## 🛠 开发指南

### 验证工作流

```bash
# 静态检查（严格 TypeScript、ESLint、Prettier、cargo fmt/check/clippy、WASM、文档）
pnpm check

# 完整测试
pnpm test
```

首次跑浏览器相关测试前：

```bash
pnpm exec playwright install chromium --only-shell
# Linux CI 额外加 --with-deps
```

| 检查项         | 命令                | 说明                                       |
| -------------- | ------------------- | ------------------------------------------ |
| 启动与恢复     | `pnpm test:js`      | Vue 启动成功与受控恢复                     |
| 原生引擎       | `pnpm test:native`  | 无窗口 Rust 探针                           |
| 浏览器冒烟     | `pnpm smoke`        | 在 `/` 与 `/craftverse/` 构建并跑 Chromium |
| 文档与 Schema  | `pnpm check:docs`   | 公开链接、SDK Schema、错误命名空间         |
| 全量浏览器测试 | `pnpm test:browser` | `build` + Playwright                       |

失败证据保存在 `test-results/`。

### WASM / ABI 约定

- `pnpm wasm` 使用仓库固定的 Rust **1.101.0** 与 Node.js **24.24.0** 生成绑定。
- 绑定通过标准 WebAssembly API 检查 `cv_abi() == 1`。
- 变更导出签名或内存约定时，**同步升级两端 ABI 号** 并一起发布。
- 修改 Rust 后请重跑 `pnpm dev`。

### 仓库规范

- 提交 `Cargo.lock` 与 `pnpm-lock.yaml`，不要提交构建输出、生成绑定或本地凭据。
- 普通推送不发布 Release、不部署站点。
- PR 与 main 使用同一组 **只读** CI 检查；第三方 Action 按完整 commit SHA 固定。

### 架构与扩展

- 依赖方向：`game` → `engine`，第三方 Mod 只依赖公开契约。详见 [docs/architecture.md](docs/architecture.md)。
- 扩展形态：

| 想做什么               | 选择                                   |
| ---------------------- | -------------------------------------- |
| 新增方块、配方或玩法   | **Mod**（声明式数据 + 可选 WASM 逻辑） |
| 替换纹理 / 模型 / 声音 | **Resource Pack**（资源包）            |
| 调整光照与后处理       | **Shader Pack**（光影包）              |
| 分享一组扩展配置       | **Modpack**（整合包）                  |

### 联机（规划中）

- **加入房间**：房主本地世界开房，浏览器负责模拟与保存。
- **加入独立服务器**：连接原生 Rust 服务端，世界保存在服务器上。

更多设计说明见 [docs/architecture.md](docs/architecture.md) 与 [docs/web-client.md](docs/web-client.md)。

### 本地开发文档

完整复验清单、CI 权限边界与开发产物归档说明：

- 📖 [docs/development.md](docs/development.md)
- 📖 [docs/README.md](docs/README.md)

---

## 💖 致谢

**Craftverse** 站在这些优秀项目与社区的肩上：

<table>
  <tr>
    <td align="center">
      <a href="https://www.rust-lang.org/">
        <img src="https://raw.githubusercontent.com/simple-icons/simple-icons/develop/icons/rust.svg" width="48" height="48" alt="Rust" /><br />
        <sub><b>Rust</b></sub>
      </a>
    </td>
    <td align="center">
      <a href="https://webassembly.org/">
        <img src="https://raw.githubusercontent.com/simple-icons/simple-icons/develop/icons/webassembly.svg" width="48" height="48" alt="WebAssembly" /><br />
        <sub><b>WebAssembly</b></sub>
      </a>
    </td>
    <td align="center">
      <a href="https://vuejs.org/">
        <img src="https://raw.githubusercontent.com/simple-icons/simple-icons/develop/icons/vuedotjs.svg" width="48" height="48" alt="Vue" /><br />
        <sub><b>Vue</b></sub>
      </a>
    </td>
    <td align="center">
      <a href="https://vite.dev/">
        <img src="https://raw.githubusercontent.com/simple-icons/simple-icons/develop/icons/vite.svg" width="48" height="48" alt="Vite" /><br />
        <sub><b>Vite</b></sub>
      </a>
    </td>
    <td align="center">
      <a href="https://github.com/gfx-rs/wgpu">
        <img src="https://raw.githubusercontent.com/simple-icons/simple-icons/develop/icons/wgpu.svg" width="48" height="48" alt="wgpu" /><br />
        <sub><b>wgpu</b></sub>
      </a>
    </td>
    <td align="center">
      <a href="https://vitest.dev/">
        <img src="https://raw.githubusercontent.com/simple-icons/simple-icons/develop/icons/vitest.svg" width="48" height="48" alt="Vitest" /><br />
        <sub><b>Vitest</b></sub>
      </a>
    </td>
    <td align="center">
      <a href="https://pnpm.io/">
        <img src="https://raw.githubusercontent.com/simple-icons/simple-icons/develop/icons/pnpm.svg" width="48" height="48" alt="pnpm" /><br />
        <sub><b>pnpm</b></sub>
      </a>
    </td>
    <td align="center">
      <a href="https://github.com/features/actions">
        <img src="https://raw.githubusercontent.com/simple-icons/simple-icons/develop/icons/githubactions.svg" width="48" height="48" alt="GitHub Actions" /><br />
        <sub><b>GitHub Actions</b></sub>
      </a>
    </td>
  </tr>
</table>

- 感谢每一位提出 issue、讨论设计、编写文档与 Mod 的贡献者。
- 感谢把体素、沙盒与开放模组文化带到网页的先行者们。
- 感谢 **MiMo** 与 **Codex** 在开发过程中的协助。
- 感谢 **Minecraft** 与 [Horizon](https://github.com/horizon-rust/horizon) 带来的灵感。
- 特别感谢正在阅读本 README 的 **你** —— 下一块方块，也许就来自你的创意。

---

<div align="center">

**⭐ 如果 Craftverse 让你感到有趣，欢迎 Star 本仓库持续关注进展**

<sub>Crafted with ❤️ · Voxel · Rust · WebAssembly · Source-Available</sub>

</div>
