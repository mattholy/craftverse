# Craftverse 项目概要

Craftverse Engine 是面向浏览器的通用体素游戏引擎，用 Rust 和 WASM 实现。Craftverse 是基于它开发的第一款原创方块沙盒游戏，支持单机，计划支持玩家房间和独立服务器。性能以同场景实测为准。

架构验收要能替换整套玩法。使用相同的引擎、客户端与宿主构建，选择一套不依赖 `craftverse` 的包，也应能创建世界、交互、保存和重载。

# Craftverse 开发指南

本项目分为三个板块：

- 游戏客户端，位于`game`
- 独立服务器，位于`server`
- Mod SDK，位于`mod_sdk`

另有 `scripts/`（构建与校验脚本）、`tests/`（Playwright 浏览器用例）、`docs/`（公开文档）、`design/`（设计笔记，不参与 lint 与发布）。

## 环境与工具链

版本是钉死的，换版本会破坏构建与 CI：

- Node.js **24.24.0**（`.node-version`）、pnpm **10.34.10**（`corepack enable`）、Rust **1.101.0** + `wasm32-unknown-unknown`（`rust-toolchain.toml` 自动安装）。
- pnpm workspace 包含 `game/client`（`@craftverse/client`）与 `server/panel`（`@craftverse/panel`）。Rust workspace 见根 `Cargo.toml`：`craftverse-engine`、`craftverse-simulation`、`craftverse-headless`、`craftverse-session`、`craftverse-renderer`、`craftverse-content`、`craftverse-wasm-bindings`、`craftverse-server`。
- 依赖安装用 `pnpm install --frozen-lockfile`。要提交 `Cargo.lock` 与 `pnpm-lock.yaml`，不提交构建输出、生成绑定与本地凭据（`.cv-builds/`、`game/client/src/generated/`、`dist/` 均已忽略）。

## 常用命令

| 命令          | 用途                                                                 |
| ------------- | -------------------------------------------------------------------- |
| `pnpm dev`    | 生成 WASM 绑定并启动客户端开发服务器                                 |
| `pnpm build`  | `cargo build --workspace` + WASM + 客户端构建                        |
| `pnpm check`  | `check:js` + `check:rust` + `check:wasm` + `check:docs`              |
| `pnpm test`   | `test:js` + `test:native` + `smoke`                                  |
| `pnpm format` | Prettier + `cargo fmt`                                               |
| `pnpm wasm`   | 重新生成 `game/client/src/generated`（`engine.wasm`/`engine.js` 等） |

### 按改动范围验证

单个任务只跑与本次改动直接相关的检查和测试，覆盖实际玩法及相关失败分支。优先按用例名、文件或模块筛选。在阶段结束时统一跑完整回归，包括 `pnpm check`、`pnpm test` 和该阶段涉及的专项套件。下文列出的整套命令按此节奏执行。

- JS 单测：`pnpm test:js`（Vitest，用例在 `game/client/src/**/*.test.ts`）；跑单个文件 `pnpm --filter @craftverse/client exec vitest run src/i18n.test.ts`。
- 原生探针：`pnpm test:native`（`scripts/native-test.mjs`）。无窗口回放：`cargo run --locked -q -p craftverse-headless -- --ticks 100`。
- 浏览器：`pnpm smoke`（依次在 `/` 与 `/craftverse/` 两个 base 构建并跑 Chromium）、`pnpm test:browser`（build + Playwright，用例在 `tests/*.spec.js`）。已构建后跑单个用例：`pnpm exec playwright test tests/ui.spec.js`（`test:browser:inner` 会先重新 build，较慢）。首次先 `pnpm exec playwright install chromium --only-shell`（Linux 再加 `--with-deps`）。失败证据落在 `test-results/`。
- `pnpm check:docs` 校验公开文档链接、Mod Schema 与错误命名空间；`pnpm check:i18n` 校验语言包键与 Vue 模板。

## 容易踩的坑

- `game/client/src/generated/` 是 `pnpm wasm`/`pnpm dev` 产物，不要手改或提交；改了 Rust 导出后必须重跑 `pnpm dev`，否则浏览器加载的是旧绑定。
- WASM ABI 固定为 `cv_abi() == 4`（见 `game/engine/src/browser.rs` 与 `scripts/wasm.mjs`）。改动导出签名或内存约定时，**同步升级两端 ABI 号**并一起发布。
- 子路径部署用 `CV_BASE=/craftverse/ pnpm build` 再 `CV_BASE=/craftverse/ pnpm preview`；冒烟已覆盖两个 base，不要只测 `/`。诊断深链接 `/#/diagnostics`。
- CI（`.github/workflows/ci.yml`）分 js / rust / wasm / docs 四个只读作业，与本地 `pnpm check:<x>` 对齐；`docs/development.md` 记录开发产物归档（`CV_ARCHIVE=1`、`CV_VERSION`、`GITHUB_SHA`）与 Pages 演练（`pnpm test:pages`）的约定。
- 改动可玩会话、包映射或界面权限时，先验证受影响的交互。阶段结束时运行 `pnpm test:packages`，用受信测试配置复验附加包和独立根包。发布前使用无 CV_GAME_CONFIG 的常规构建。
- 示例 Mod 通过 `pnpm check:docs` 只是静态校验通过，**不代表游戏内可加载**（内置 UI 示例已接入，玩家自行安装外部包尚未开放）。

## 设计参考

- 在设计或逻辑方面有疑问（方块行为、合成与加工、世界生成、交互规则等体素沙盒常见机制）时，可查阅[中文 Minecraft Wiki](https://zh.minecraft.wiki/)作为设计参考，不必凭空猜测玩法细节。Wiki 只作机制设计的参考来源，不照搬其文案与资源（见[数字资产](#数字资产)）。

## 引擎与官方基础 Mod 的边界

Craftverse 官方游戏是 Craftverse Engine 的第一个使用者。将 `game/content/` 中的官方玩法按默认随游戏提供的基础 Mod（“0 号 Mod”）设计。目标是替换整套官方内容和规则后，仍能用同一引擎构建另一款体素游戏。

“0 号”只表示官方率先使用公开扩展接口。包 ID 沿用 `craftverse`，加载顺序按依赖解析。禁止依赖固定编号、首个加载位置或官方专用的权限和执行分支。

当前阶段冻结官方方块范围，以用户整理的非教育类方块清单为准。新增官方方块前核对清单条目，找不到对应项就不新增。SDK 示例和独立测试包只用于验证扩展能力，不加入默认世界、创造目录、配方或地形。

官方基础玩法以第一人称瞄准、破坏方块、沿命中面放置和使用物品为主。创造模式也按目标方块交互。选区、批量填充、复制粘贴和编辑历史等地图编辑工具交给可选 Mod，不在基础 Mod 或客户端内建。引擎保留通用事务与回滚机制，Mod 只能通过公开接口提交宿主授权的操作。

决定新功能放在哪一层时，先问三个问题。

1. 换一款体素游戏，哪些机制仍然可以复用？
2. 第三方 Mod 要创造同类玩法，需要哪些公开接口？
3. 单机、房主和独立服务器需要共享哪些执行与校验逻辑？

将通用机制放入引擎，通过公开契约提供扩展点。具体内容、默认规则和数值由基础 Mod 定义。例如，引擎负责加工计时、检查产物空间和原子扣料，基础 Mod 定义砖窑接受哪些燃料、烧制多久、产出什么。缺少通用能力时，先补齐扩展契约和实现，再由官方玩法使用。

### 临时实现与迁移

- 新增接口先写明包作者可用的契约、能力限制和失败行为。仅在 Rust 内部公开函数、让官方包直接调用内部模块，均不能证明第三方可用。内嵌包与外部包共用加载和权限检查。
- 原型确需临时固定 ID、下标、官方资源路径或规则时，在使用处写 `TODO(CV-编号)`，并在根目录 [TODO.md](TODO.md) 用同一编号记录理由、影响范围、替换任务和退出测试。不能借此绕过授权或破坏存档。移除时同步清理注释和登记。
- 区分包内数据、测试夹具、旧档迁移映射与运行时特判。包内数据、测试夹具和按版本隔离的迁移表可保留具体 ID。不要将临时规则从引擎搬到 Vue、渲染器或独立服后当作解耦完成。
- 首次正式发布 Release 前处于从零到一的开发阶段，允许直接更改玩法包、生成器、原型 ID 和存档格式。无需兼容旧开发存档、维护迁移路径或归档旧包。清理本轮测试存档后新建世界，验证当前构建能正常交互、保存、退出和重开。首次正式发布时再确定兼容基线。

### 玩法系统的 Mod 扩展验收

每个玩法系统在设计和验收时都要回答下面的问题。

> 如果第三方开发者明天想增加同类内容，他能否仅通过公开的扩展接口实现？

- 分别验证在官方游戏上增加内容，以及不加载官方包时运行替代玩法。后一种只切换包与世界配置，不改引擎、客户端、服务端或测试专用注册逻辑。依赖官方内容的附加包缺少依赖时应明确拒绝。
- 官方内容与 Mod 共用注册、校验和执行路径。内置数据可随构建打包。具体内容用带命名空间的稳定 ID 引用，运行时编号只在当前映射内有效。客户端、房主和独立服复用同一套权威规则。
- 用独立命名空间的最小样例验证答案。添加样例时只改包内容，通过实际玩法入口验证效果，并覆盖无效输入。涉及持久化或联机时，复验重载或多端一致性。静态校验和注册成功不能替代玩法验证。
- 在验收记录中写明公开契约、样例和复现步骤。缺少接口时记录具体限制与跟进任务，区分实验性能力、正式支持和未开放能力。凡承诺可扩展的玩法，样例通过后才能签收。授权、身份和权威校验始终由宿主管理。

## 游戏客户端

- 架构设计必须优先考虑扩展性，尤其是第三方 Mod：接口与数据格式要为 Mod 留出正式扩展点，不要把玩法逻辑写死在客户端内部，避免日后无法被 Mod 覆盖或挂接。
- `game/client` 为 Vue 3 + Vite 8 + vue-i18n，`game/engine`、`game/content` 为 Rust 引擎与内容（wgpu / WASM）。依赖方向：`game` → `engine`，第三方 Mod 只依赖公开契约。
- 坐标系、固定步长、动作回放、失败恢复等约定见 `game/engine/README.md`；世界模板与群系采样见 `game/content/README.md`（固定样本 `tests/fixtures/atlas.json`，回放 `pnpm test:replay`）。

### 国际化

- 所有面向玩家、服主和命令行使用者的文案都要国际化，包括状态、报错、重试提示、无障碍标签和动态消息。新增功能同步更新所有语言，保持键和命名占位符一致。不要在业务逻辑里拼接句子或用译文判断状态。
- 客户端和无窗口游戏宿主使用 `game/localization/<语言标签>.json`，独立服务端使用 `server/localization/<语言标签>.json`，服主管理面板使用 `server/panel/localization/<语言标签>.json`。目前提供 `zh-CN.json`、`en-US.json`，缺省和缺键回退到 `zh-CN`。
- Vue 通过 `game/client/src/i18n.ts` 调用 vue-i18n。按浏览器偏好逐项匹配完整标签和主语言，响应 `languagechange`。异步状态保留消息键和参数，显示时再翻译。Worker 和 Rust/WASM 返回稳定的 `cv:<错误码>[:<参数>]`，浏览器端统一翻译。
- 原生 Rust 在宿主输出边界用 `craftverse_engine::localization::Messages` 读取编译时嵌入的 JSON，语言优先级为 `CV_LANG`、`LC_ALL`、`LC_MESSAGES`、`LANG`。协议字段、存档、注册 ID、机器输出和内部调试信息保持稳定，不能把底层原始报错直接当作用户提示。
- 涉及界面或 Rust 输出时复验对应的浏览器或原生测试，覆盖中英文和不支持的语言。修改语言包或 Vue 模板后运行 `pnpm check:i18n`。

## 独立服务器

- 架构设计必须优先考虑扩展性，尤其是第三方 Mod：服务端规则与校验同样要为 Mod 留出正式扩展点，不要把玩法规则写死在服务端内部，避免日后无法被 Mod 扩展或替换。
- `server/` 为独立 Rust 服务端（`craftverse-server`），须在无浏览器、无 GPU 环境运行；使用 `pnpm dev:server` 构建并启动游戏服与管理面板。直接打包 Rust 服务端前先运行 `pnpm build:panel` 嵌入前端。改动管理功能后运行 `pnpm test:panel`，联机权限另跑 `pnpm test:multiplayer`。网络、凭据与部署见 `server/README.md`。

## Mod开发

无论是您想要开发此游戏的Mod，还是想完善此游戏的mod_sdk，请先阅读`mod_sdk/AGENTS.md`和`mod_sdk/README.md`，了解Mod开发的基本流程和注意事项。
此处不再赘述。

# 数字资产

- 官方基础材质包根目录为 `game/content/resources/default/`。开发时以用户提供的 `game/content/resources/.mc/` 为只读源，按 ID 映射复制原始贴图，见[基础 Mod 说明](game/content/README.md#内建方块材质)。P19 负责玩家自行导入资源包。
- 不二次分发 Mojang 资源。临时文件只供本机开发与预览，不能提交、写入测试快照或加入发布与离线构建。发布资源须有可核实的来源与分发权。
