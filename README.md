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

[快速开始](#-快速开始) · [玩家指南](docs/web-client.md) · [服主管理](server/README.md#服主管理面板) · [Mod 创作](mod_sdk/README.md) · [开发指南](#-开发指南) · [项目结构](#项目结构)

</div>

---

## 🌌 简介

**Craftverse** 是一款第一人称方块沙盒游戏。你可以在创造模式里搭建自动运转的工坊，也可以在生存模式里采集材料、合成工具、种植小麦，或前往下界探索巨型菌林和熔岩瀑布。单人世界默认保存在浏览器本地。

**Craftverse Engine** 用 Rust 实现世界生成、模拟与存储，通过 WebAssembly 在浏览器中运行，并使用 WebGPU 渲染。Craftverse 是引擎上的第一款游戏，随游戏提供的[官方基础 Mod](game/content/README.md) 定义方块、配方和世界规则。开发者可以扩展这套玩法，也可以替换整个基础包。

### 当前进度

| 入口                                      | 当前可以做什么                                                                                                 |
| ----------------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| [单人游戏](docs/web-client.md#单人入口)   | 创建或导入角色，按种子生成世界，保存进度，导出可分享的世界副本。                                               |
| [好友房间](#本机联机)                     | 房主从暂停菜单开放世界，审核加入申请、分配建造权限并保存进度。                                                 |
| [独立服务器](#启动独立服务器和管理面板)   | 用一个镜像启动游戏服和管理面板。所有玩家离开后，服务器仍可运行。                                               |
| [服主管理](server/README.md#服主管理面板) | 通过网页面板或 [MCP](server/README.md#agent-与-mcp) 查看状态、管理成员与模组、发送公告、重启游戏服和导出世界。 |
| [Mod 开发](mod_sdk/README.md)             | 参考独立项目 [craftverse-mod-backpack](https://github.com/mattholy/craftverse-mod-backpack) 制作外部模组。     |

**开发版范围**　游玩需要支持 WebGPU 的桌面版 Chrome 或 Edge。联机目前限同一台电脑上的浏览器，访客使用简化视图。服主管理面板支持中英文、手机访问和 [HTTPS 反向代理](server/README.md#反向代理)。服主和玩家可以从本地或 GitHub 安装 `.cvpack`。包内清单决定它是模组、材质包还是光影包。公网联机和外部脚本执行尚未开放。

**长期目标**　引擎以超过 4,000 格的世界高度和数十公里的渲染距离为目标，实际表现以同场景实测为准。官方玩法逐步迁移到与第三方 Mod 共用的公开接口，详见[开发记录](docs/content-compatibility.md)和[待迁移项](TODO.md)。

### 项目结构

| 入口                                    | 面向谁       | 内容                                      |
| --------------------------------------- | ------------ | ----------------------------------------- |
| [game/](game/README.md)                 | 游戏开发者   | 游戏客户端与官方玩法                      |
| [game/engine/](game/engine/README.md)   | 引擎开发者   | Rust 体素引擎（wgpu / WASM）              |
| [game/content/](game/content/README.md) | 内容开发者   | 官方基础 Mod 与世界模板                   |
| [server/](server/README.md)             | 服务端与服主 | 独立 Rust 游戏服、Web 管理面板与 MCP 接口 |
| [mod_sdk/](mod_sdk/README.md)           | 第三方作者   | Mod 格式、打包工具与编程助手指引          |
| [docs/](docs/README.md)                 | 玩家与开发者 | 公开指南与架构说明                        |

---

## 🚀 快速开始

每个 [正式 Release](https://github.com/mattholy/craftverse/releases) 提供三项交付物。客户端和服务端镜像从 GHCR 拉取，Mod SDK 从 Release 附件下载。**玩单机只需客户端**。镜像面向 Linux/amd64，使用 Docker Desktop 时请选择 Linux 容器。

先在终端设置版本号。把示例日期换成 Release 标题中的完整版本，客户端和服务端使用同一版本。首次发布前可[从源码运行](#从源码运行)。

```bash
CV_RELEASE=v2026.12.29  # 示例，请换成已发布版本
```

### 启动客户端

```bash
docker run -d --name craftverse-client -p 127.0.0.1:8080:8080 \
  "ghcr.io/mattholy/craftverse-client:${CV_RELEASE}"
```

用支持 WebGPU 的桌面版 Chrome 或 Edge 打开 [http://localhost:8080](http://localhost:8080/)，创建角色后选择「单人游戏」。单人存档保存在浏览器里，请固定使用这个地址和浏览器配置。

### 启动独立服务器和管理面板

需要本机多人游戏时，在同一终端启动服务端。一个容器同时提供管理面板（TCP 8081）和 WebTransport 游戏连接（UDP 25565）。

```bash
docker run -d --name craftverse-server --stop-timeout 60 \
  -p 127.0.0.1:8081:8081/tcp -p 127.0.0.1:25565:25565/udp \
  -e CV_ORIGIN=http://localhost:8080 -v craftverse-worlds:/data \
  "ghcr.io/mattholy/craftverse-server:${CV_RELEASE}"
docker logs craftverse-server
```

1. 用日志中的临时密码登录[管理面板](http://127.0.0.1:8081/)，设置新密码。请勿分享启动日志。
2. 在「世界管理」创建或导入世界，点击「启动」。每次重启服务端后都需要重新启动世界。
3. 在客户端选择「多人游戏」→「独立服务器」，粘贴服务端日志里的完整地址（含证书指纹）。进程重启后请重新复制地址。若更改客户端地址，请同步调整 `CV_ORIGIN`。

世界、已安装包和管理凭据保存在 `craftverse-worlds` 卷中。重建容器时请挂载原卷。备份、模组安装、反向代理和 MCP 配置见[服主指南](server/README.md#服主管理面板)。

### 下载 Mod SDK

在同一版 Release 的 **Assets** 中下载 `mod_sdk-<版本>.zip`，按发布说明核对 SHA-256。解压后从 `README.md` 和 [cvpack.md](mod_sdk/cvpack.md) 开始。用 Python 3.9+ 在 SDK 目录中打包已有的 Mod 项目：

```bash
python3 -m venv .venv
.venv/bin/python -m pip install 'jsonschema>=4.18,<5'
.venv/bin/python cvpack.py ../craftverse-mod-backpack dist
```

示例假设已将[随行背包项目](https://github.com/mattholy/craftverse-mod-backpack)放在 SDK 旁边。生成的 `.cvpack` 可在游戏的「内容管理」中安装，再到世界配置中启用。

---

## 🛠 开发指南

### 从源码运行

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

如需从源码构建独立服，在仓库根目录运行 `docker compose up -d --build server`，再用 `docker compose logs server` 查看首次登录信息。[compose.yaml](compose.yaml) 默认允许 `pnpm dev` 的网页来源 `http://localhost:5173`。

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

| 检查项         | 命令                | 说明                                              |
| -------------- | ------------------- | ------------------------------------------------- |
| 启动与恢复     | `pnpm test:js`      | Vue 启动成功与受控恢复                            |
| 原生引擎       | `pnpm test:native`  | 无窗口 Rust 探针                                  |
| 浏览器冒烟     | `pnpm smoke`        | 在 `/` 与 `/craftverse/` 构建并跑 Chromium        |
| 发布演练       | `pnpm test:matrix`  | [验证两个镜像、SDK 和站点回退](docs/rehearsal.md) |
| 管理面板       | `pnpm test:panel`   | 登录、改密、游戏管理、MCP 与 HTTPS 反向代理       |
| 文档与 Schema  | `pnpm check:docs`   | 公开链接、SDK Schema、错误命名空间                |
| 全量浏览器测试 | `pnpm test:browser` | `build` + Playwright                              |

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
