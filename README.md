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
![multiplayer](https://img.shields.io/badge/multiplayer-local%20testing-0284C7?style=for-the-badge)
![mods](https://img.shields.io/badge/mods-trusted%20packages-22C55E?style=for-the-badge)
[![license](https://img.shields.io/badge/license-MITNC--1.1-red?style=for-the-badge)](LICENSE)

**Craftverse · 浏览器里的方块沙盒与可复用的体素引擎**

从搭建第一座工坊，到设计一整套游戏规则。

[运行指南](#-运行指南) · [玩家指南](docs/web-client.md) · [服主管理](server/README.md#服主管理面板) · [Mod 创作](mod_sdk/README.md) · [开发指南](#-开发指南) · [项目结构](#项目结构)

</div>

---

## 🌌 简介

**Craftverse** 是一款第一人称方块沙盒游戏。你可以在创造模式里搭建自动运转的工坊，也可以在生存模式里采集材料、合成工具、种植小麦，或前往下界探索巨型菌林和熔岩瀑布。单人世界默认保存在浏览器本地。

**Craftverse Engine** 用 Rust 实现世界生成、模拟与存储，通过 WebAssembly 在浏览器中运行，并使用 WebGPU 渲染。Craftverse 是引擎上的第一款游戏，随游戏提供的[官方基础 Mod](game/content/README.md) 定义方块、配方和世界规则。开发者可以扩展这套玩法，也可以替换整个基础包。

### 当前进度

| 入口                                                  | 当前可以做什么                                                                                                 |
| ----------------------------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| [单人游戏](docs/web-client.md#单人入口)               | 创建或导入角色，按种子生成世界，保存进度，导出可分享的世界副本。                                               |
| [好友房间](#本机联机)                                 | 房主从暂停菜单开放世界，审核加入申请、分配建造权限并保存进度。                                                 |
| [独立服务器](#用-docker-compose-启动多人服和管理面板) | 用 Docker Compose 启动游戏服和管理面板。所有玩家离开后，服务器仍可运行。                                       |
| [服主管理](server/README.md#服主管理面板)             | 通过网页面板或 [MCP](server/README.md#agent-与-mcp) 查看状态、管理成员与模组、发送公告、重启游戏服和导出世界。 |
| [Mod 开发](mod_sdk/README.md)                         | 参考独立项目 [craftverse-mod-backpack](https://github.com/mattholy/craftverse-mod-backpack) 制作外部模组。     |

**开发版范围**　游玩需要支持 WebGPU 的桌面版 Chrome 或 Edge。联机目前限同一台电脑上的浏览器，访客使用简化视图。服主管理面板支持中英文、手机访问和 [HTTPS 反向代理](server/README.md#反向代理)。服主和玩家可以从本地或 GitHub 安装 `.cvpack`。包内清单决定它是模组、材质包还是光影包。公网联机和外部脚本执行尚未开放。

**长期目标**　引擎以超过 4,000 格的世界高度和数十公里的渲染距离为目标，实际表现以同场景实测为准。官方玩法逐步迁移到与第三方 Mod 共用的公开接口，详见[开发记录](docs/content-compatibility.md)和[待迁移项](TODO.md)。

### 项目结构

| 入口                                    | 面向谁       | 内容                                      |
| --------------------------------------- | ------------ | ----------------------------------------- |
| [game/](game/README.md)                 | 游戏开发者   | 游戏客户端与官方玩法                      |
| [game/engine/](game/engine/README.md)   | 引擎开发者   | Rust 体素引擎（wgpu / WASM）              |
| [game/content/](game/content/README.md) | 内容开发者   | 官方基础 Mod 与世界模板                   |
| [server/](server/README.md)             | 服务端与服主 | 独立 Rust 游戏服、Web 管理面板与 MCP 接口 |
| [mod_sdk/](mod_sdk/README.md)           | 第三方作者   | Mod 格式、示例与编程助手指引              |
| [docs/](docs/README.md)                 | 玩家与开发者 | 公开指南与架构说明                        |

---

## 🚀 运行指南

### 用 Docker Compose 启动多人服和管理面板

在仓库根目录执行下面的命令。首次启动时，从容器日志中读取临时密码，打开 [管理面板](http://127.0.0.1:8081/) 登录并设置 8 至 128 位新密码。请限制日志访问，不要把含密码的启动日志发给他人。

```bash
docker compose up -d --build server
docker compose logs server
```

**启动进程后没有活跃世界。** 在「世界管理」中创建世界，填写名称和种子，选择游戏模式，按需激活模组、材质包和光影包，也可以导入 `.cvworld`。创建或导入后点击「启动」。每台服务器有 5 个世界槽，同一时间只运行一个世界。切换时玩家进入等待界面，所需包齐全后自动加入。世界进度、背包、权限和聊天分别保存。重启进程后需重新选择世界。

点击世界卡片上的「编辑」可改名、调整材质包优先级或选择光影包。修改模组前请先停止该世界。在「模组与资源包」选择本地 `.cvpack` 文件或填写公开 GitHub 地址。材质列表上方覆盖下方，默认材质固定在最底部。加入时必须备齐当前世界所需的包。玩家可以确认从 GitHub 安装，或向服主索取本地包。辉光强度等个人设置由玩家自行决定。支持的格式、示例和限制见[安装指南](server/README.md#模组与资源包)。

仓库中的 [compose.yaml](compose.yaml) 从源码构建。两个端口默认只发布到宿主机回环地址。TCP 8081 提供 HTTP 面板和 `/mcp`，UDP 25565 提供 WebTransport 游戏连接。

```yaml
services:
  server:
    build:
      context: .
      dockerfile: server/Dockerfile
    stop_grace_period: 1m
    ports:
      - '127.0.0.1:8081:8081/tcp'
      - '127.0.0.1:25565:25565/udp'
    environment:
      CV_ORIGIN: ${CV_ORIGIN:-http://localhost:5173}
      CV_PANEL_URL:
      CV_WORLD_DIR: /data
    volumes:
      # 管理凭据、世界存档、已安装包和历史记录共用此卷
      - worlds:/data
volumes:
  worlds:
```

**只需挂载一个数据卷 `worlds:/data`。** 服务端直接使用文件保存世界、已安装包、聊天、控制台历史和管理凭据，无需 SQLite 或单独的数据库容器。备份前运行 `docker compose stop server`，复制整个卷（含隐藏目录 `.cv-admin`），再运行 `docker compose start server`。请勿用 `docker compose down -v` 删除存档卷。导出的分享副本不含玩家记录和模组文件。详见[数据目录与恢复](server/README.md#数据目录与恢复)。

- 游戏客户端另行启动。当前开发版支持本机网页联机，`CV_ORIGIN` 填游戏网页的准确来源。将控制台的完整游戏地址（含证书指纹）粘贴到「多人游戏」。
- 在面板前使用反向代理时，将 `CV_PANEL_URL` 设为服主实际访问的完整 HTTPS 地址（例如 `https://admin.example.org/ops/cv/`），重新运行 `docker compose up -d server`。代理须保留外部 Host、Origin、Authorization 和路径前缀。该例的 Agent 地址为 `https://admin.example.org/ops/cv/mcp`。HTTP 代理只处理管理流量。详见[反向代理示例与服主指南](server/README.md#反向代理)。
- 使用面板前请先阅读[权限、存档和 MCP 说明](server/README.md)。面板中重启当前世界会保留监听地址和管理会话，玩家会重新加入。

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
