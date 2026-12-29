# Craftverse

Craftverse 是一个面向浏览器的体素沙盒游戏与可复用引擎项目。当前可运行浏览器外壳、Rust WASM 探针和无窗口版本探针，Mod 格式草案可静态验证。尚未实现可玩世界。

| 入口                                  | 用途                                                    |
| ------------------------------------- | ------------------------------------------------------- |
| [game/](game/README.md)               | 游戏客户端与官方玩法                                    |
| [game/engine/](game/engine/README.md) | Rust 体素引擎，计划用 wgpu 渲染并通过 WASM 在浏览器运行 |
| [server/](server/README.md)           | 独立 Rust 多人服务端                                    |
| [mod_sdk/](mod_sdk/README.md)         | 第三方 Mod 开发入口，含示例、JSON Schema 和编程助手指引 |
| [docs/](docs/README.md)               | 公开说明文档                                            |

想试做一个方块？从 [Mod 开发快速入门](mod_sdk/README.md) 开始，无需先构建游戏。

[本地开发与验证](docs/development.md)
