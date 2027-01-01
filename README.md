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
![world](https://img.shields.io/badge/world-local%20prototype-94A3B8?style=for-the-badge)
![mods](https://img.shields.io/badge/mods-static%20validation-22C55E?style=for-the-badge)
[![license](https://img.shields.io/badge/license-MITNC--1.1-red?style=for-the-badge)](LICENSE)

**面向浏览器的通用体素引擎与第一款方块沙盒游戏**

你的下一款体素游戏，何不跑在浏览器里呢？

[快速开始](#-运行指南) · [开发指南](#-开发指南) · [项目结构](#项目结构) · [Mod 创作](mod_sdk/README.md) · [公开文档](docs/README.md)

</div>

---

## 🌌 简介

**Craftverse Engine** 提供可复用的体素世界、模拟和渲染能力。**Craftverse** 是在它之上开发的第一款游戏。我们的目标是让官方玩法作为默认随游戏提供的基础 Mod，与第三方使用同一套公开接口。更换内容包和世界配置，就能用同一引擎运行另一款体素游戏。

| 能力              | 愿景                                                                |
| ----------------- | ------------------------------------------------------------------- |
| 🧊 **体素世界**   | 浏览器内生成、探索与建造，目标是 4000+ 格世界高度、数十公里渲染距离 |
| ⚙️ **可复用引擎** | Rust + WASM 的模拟 / 渲染 / 存储核心，可独立演进                    |
| 👥 **多人联机**   | 房间协作与独立服务器两种联机形态                                    |
| 🧩 **Mod 生态**   | 纯数据扩展、资源包、光影包与整合包                                  |
| 🔒 **可携带身份** | 加密身份包，跨设备恢复同一玩家进度                                  |

### 当前进度

目前可以在浏览器中创建本地世界、建造、管理物品、合成工具和保存进度。游戏内可体验随构建提供的界面与主题示例。[Mod SDK](mod_sdk/README.md) 提供静态校验和实验性接口说明。

同一构建已能运行官方游戏、附加方块和不依赖官方内容的独立海岸玩法。参见[受信包回归](docs/content-compatibility.md)与[剩余迁移](TODO.md)。本机可验证好友房间与[独立服管理](server/README.md)。公网联机、玩家自行安装和脚本授权尚未开放。

### 项目结构

| 入口                                    | 面向谁       | 内容                         |
| --------------------------------------- | ------------ | ---------------------------- |
| [game/](game/README.md)                 | 游戏开发者   | 游戏客户端与官方玩法         |
| [game/engine/](game/engine/README.md)   | 引擎开发者   | Rust 体素引擎（wgpu / WASM） |
| [game/content/](game/content/README.md) | 内容开发者   | 官方基础 Mod 与世界模板      |
| [server/](server/README.md)             | 服务端与服主 | 独立 Rust 多人服务端         |
| [mod_sdk/](mod_sdk/README.md)           | 第三方作者   | Mod 格式、示例与编程助手指引 |
| [docs/](docs/README.md)                 | 玩家与开发者 | 公开指南与架构说明           |

---

## 🚀 运行指南

### 用 Docker Compose 启动多人服和管理面板

在仓库根目录执行下面的命令。首次启动时，从容器日志中读取临时密码，打开 [管理面板](http://127.0.0.1:8081/) 登录并设置新密码。请限制日志访问，不要把含密码的启动日志发给他人。

```bash
docker compose up -d --build server
docker compose logs server
```

仓库中的 [compose.yaml](compose.yaml) 从源码构建。两个端口默认只发布到宿主机回环地址。TCP 8081 提供 HTTP 面板和 `/mcp`，UDP 25565 提供 WebTransport 游戏连接。命名卷同时保存世界、成员、管理员密钥和凭据，重建容器时请保留它。

```yaml
services:
  server:
    build:
      context: .
      dockerfile: server/Dockerfile
    ports:
      - '127.0.0.1:8081:8081/tcp'
      - '127.0.0.1:25565:25565/udp'
    environment:
      CV_ORIGIN: ${CV_ORIGIN:-http://localhost:5173}
      CV_PANEL_URL:
    volumes:
      - worlds:/data
volumes:
  worlds:
```

- 游戏客户端另行启动。当前开发版支持本机网页联机，`CV_ORIGIN` 填游戏网页的准确来源。将控制台的完整游戏地址（含证书指纹）粘贴到「多人游戏」。
- 在面板前使用反向代理时，将 `CV_PANEL_URL` 设为服主实际访问的完整 HTTPS 地址（例如 `https://admin.example.org/ops/cv/`），重新运行 `docker compose up -d server`。代理须保留外部 Host、Origin、Authorization 和路径前缀。该例的 Agent 地址为 `https://admin.example.org/ops/cv/mcp`。HTTP 代理只处理管理流量。详见[反向代理示例与服主指南](server/README.md#反向代理)。
- 使用面板前请先阅读[权限、存档和 MCP 说明](server/README.md)。游戏内重启会断开玩家并重载世界，面板连接保留。

### 使用 Release 中的 Docker 镜像（发布计划）

镜像计划随 [GitHub Release](https://github.com/mattholy/craftverse/releases) 一并发布，推荐从 Release 正文复制完整拉取命令与不可变 digest。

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

服务端镜像发布后，可将上方 Compose 示例中的 `build` 段替换为 Release 提供的 `image`（含 digest），并核对该版本的端口与数据目录。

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

| 命令              | 用途                                 |
| ----------------- | ------------------------------------ |
| `pnpm dev`        | 启动客户端开发服务器                 |
| `pnpm dev:server` | 构建管理面板并启动本机独立服         |
| `pnpm build`      | 构建原生目标和客户端                 |
| `pnpm check`      | JS / Rust / WASM / 文档 静态检查     |
| `pnpm test`       | 运行测试（JS + 原生 + 冒烟）         |
| `pnpm format`     | 统一 Prettier 与 rustfmt 格式        |
| `pnpm wasm`       | 重新生成 `engine.wasm` / `engine.js` |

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

| 检查项         | 命令                | 说明                                        |
| -------------- | ------------------- | ------------------------------------------- |
| 启动与恢复     | `pnpm test:js`      | Vue 启动成功与受控恢复                      |
| 原生引擎       | `pnpm test:native`  | 无窗口 Rust 探针                            |
| 浏览器冒烟     | `pnpm smoke`        | 在 `/` 与 `/craftverse/` 构建并跑 Chromium  |
| 管理面板       | `pnpm test:panel`   | 登录、改密、游戏管理、MCP 与 HTTPS 反向代理 |
| 文档与 Schema  | `pnpm check:docs`   | 公开链接、SDK Schema、错误命名空间          |
| 全量浏览器测试 | `pnpm test:browser` | `build` + Playwright                        |

失败证据保存在 `test-results/`。

### WASM / ABI 约定

- `pnpm wasm` 使用仓库固定的 Rust **1.101.0** 与 Node.js **24.24.0** 生成绑定。
- 绑定通过标准 WebAssembly API 检查 `cv_abi() == 4`。
- 变更导出签名或内存约定时，**同步升级两端 ABI 号** 并一起发布。
- 修改 Rust 后请重跑 `pnpm dev`。

### 仓库规范

- 提交 `Cargo.lock` 与 `pnpm-lock.yaml`，不要提交构建输出、生成绑定或本地凭据。
- 普通推送不发布 Release、不部署站点。
- PR 与 main 使用同一组 **只读** CI 检查；第三方 Action 按完整 commit SHA 固定。

### 架构与扩展

- 客户端、房主和独立服复用引擎。官方与第三方玩法都应只依赖公开契约。详见 [docs/architecture.md](docs/architecture.md)。
- 扩展形态：

| 想做什么               | 选择                                   |
| ---------------------- | -------------------------------------- |
| 新增方块、配方或玩法   | **Mod**（声明式数据 + 可选 WASM 逻辑） |
| 替换纹理 / 模型 / 声音 | **Resource Pack**（资源包）            |
| 调整光照与后处理       | **Shader Pack**（光影包）              |
| 分享一组扩展配置       | **Modpack**（整合包）                  |

### 本机联机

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
- 感谢 [Minecraft Wiki（中文）](https://zh.minecraft.wiki/) 提供的方块与机制资料参考。
- 特别感谢正在阅读本 README 的 **你** —— 下一块方块，也许就来自你的创意。

---

<div align="center">

**⭐ 如果 Craftverse 让你感到有趣，欢迎 Star 本仓库持续关注进展**

<sub>Crafted with ❤️ · Voxel · Rust · WebAssembly · Source-Available</sub>

</div>
