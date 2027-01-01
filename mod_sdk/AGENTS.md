# Mod 开发指引

本目录是可独立使用的 SDK。阅读 [README](README.md) 和 [外部包制作](cvpack.md)，参考独立仓库 [craftverse-mod-backpack](https://github.com/mattholy/craftverse-mod-backpack) 制作外部包。SDK 不再附带示例目录，构建和校验无需下载参考仓库。

1. 先核对目标宿主支持的加载入口和能力。外部包使用根清单 `manifest.cv.json`，按 [外部包制作](cvpack.md) 检查包内路径、类型、权限和图标。
2. 根据用户需求选择独立输出目录。若目录已存在，先检查内容。同步更新命名空间、引用和文件名，保留已发布内容的稳定 ID。
3. 用 schemas/ 下的 JSON Schema 确认字段和取值。需要模型、碰撞、属性组合或发光时参照 README 的「方块定义与静态检查」。物品、合成、加工和初始配置见[工坊](workshop.md)。界面扩展见 README 的「声明式游戏界面 UI 1」。
4. 只使用公开契约的字段和宿主已开放的绑定。若缺少所需事件、WASM 或其他接口，列出缺失能力和已完成部分，不自行改变 Schema 或假定授权。
5. 用 `python3 cvpack.py 源码目录 输出目录` 校验并打包支持的界面、主题或辉光包。报告包目录、包 ID、校验命令、实测结果和未验证范围。静态校验通过后仍需从真实入口安装、启用、交互、保存并重开。在主仓库可按[根包文档](game.md)运行 `pnpm test:packages` 复验受信包。受信包通过仅说明该组合可用。
