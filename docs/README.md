# Craftverse 公开文档

## 开发入口

- [本地开发与验证](development.md)
- [山谷基准与渲染决策](benchmark.md)
- [发行演练与恢复](rehearsal.md)

- [仓库结构与依赖方向](architecture.md)
- [官方玩法迁移基线与复验步骤](content-compatibility.md)
- [单人入口、身份备份、手柄与 B 站 Toy 计划](web-client.md)
- [制作第一个纯数据 Mod](../mod_sdk/README.md)
- [给 Codex 等编程助手的工作指引](../mod_sdk/AGENTS.md)

## 扩展类型

| 想做什么                       | 选择                                            |
| ------------------------------ | ----------------------------------------------- |
| 新增方块、配方或玩法           | Mod。声明式数据和可选的 WASM 逻辑共用一种包格式 |
| 替换已有内容的纹理、模型或声音 | Resource Pack（资源包）                         |
| 调整光照与后处理               | Shader Pack（光影包）                           |
| 分享一组扩展的版本和配置       | Modpack（整合包）                               |

以上是扩展的设计分工。[SDK](../mod_sdk/README.md) 提供清单、方块和界面校验示例及实验性 WASM ABI。可在游戏中试用内置面板和主题。外部包安装、整套玩法替换和 GitHub 直装尚未开放。
