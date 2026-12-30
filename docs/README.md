# Craftverse 公开文档

## 开发入口

- [本地开发与验证](development.md)
- [山谷基准与渲染决策](benchmark.md)
- [发行演练与恢复](rehearsal.md)

- [仓库结构与依赖方向](architecture.md)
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

当前可尝试的是纯数据方块示例的静态校验。游戏内加载、其他扩展格式、WASM 接口和 GitHub 安装仍在设计中。
