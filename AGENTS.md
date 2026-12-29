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
