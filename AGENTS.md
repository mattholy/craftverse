# Craftverse 项目概要

Craftverse想要在浏览器里实现一个类似Minecraft的游戏，包含单人和多人游戏（加入房间或者独立服务器）。
我们采用Rust来完成比原版Java更高效的游戏引擎，从而原生实现Mod、光影等功能的支持。

# Craftverse 仓库导航

- 客户端和官方玩法放在 `game/`，可复用引擎放在 `game/engine/`，独立多人服务端放在根目录 `server/`。公开指南从 `docs/README.md` 进入。
- 制作 Mod 时先读 `mod_sdk/AGENTS.md` 和 `mod_sdk/README.md`。默认在独立目录创建作品，保留原示例。
- 公开文档和 SDK 应能在干净的仓库副本中使用，避免依赖本地未跟踪的设计资料。
- 报告结果时区分静态格式校验、游戏内加载和实机测试。

# 数字资产

- 我们不二次分发Mojang的资源，该项目所有资源为AI生成。

# 国际化

- 所有面向玩家、服主和命令行使用者的文案都要国际化，包括状态、报错、重试提示、无障碍标签和动态消息。新增功能同步更新所有语言，保持键和命名占位符一致。不要在业务逻辑里拼接句子或用译文判断状态。
- 客户端和无窗口游戏宿主使用 `game/localization/<语言标签>.json`，独立服务端使用 `server/localization/<语言标签>.json`。目前提供 `zh-CN.json`、`en-US.json`，缺省和缺键回退到 `zh-CN`。
- Vue 通过 `game/client/src/i18n.ts` 调用 vue-i18n。按浏览器偏好逐项匹配完整标签和主语言，响应 `languagechange`。异步状态保留消息键和参数，显示时再翻译。Worker 和 Rust/WASM 返回稳定的 `cv:<错误码>[:<参数>]`，浏览器端统一翻译。
- 原生 Rust 在宿主输出边界用 `craftverse_engine::localization::Messages` 读取编译时嵌入的 JSON，语言优先级为 `CV_LANG`、`LC_ALL`、`LC_MESSAGES`、`LANG`。协议字段、存档、注册 ID、机器输出和内部调试信息保持稳定，不能把底层原始报错直接当作用户提示。
- 提交前运行 `pnpm check`（含语言包与 Vue 模板校验）、`pnpm test:js`。涉及界面或 Rust 输出时复验对应的浏览器或原生测试，覆盖中英文和不支持的语言。
