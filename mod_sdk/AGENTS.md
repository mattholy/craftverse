# Mod 开发指引

本文件所在目录为 SDK 根目录。单独拿到此目录也可以完成纯数据示例。

1. 阅读同目录 README.md。用 schemas/ 下的 JSON Schema 确认字段和取值，用 examples/wind-brick/ 确认最小目录结构。需要模型、碰撞、属性组合或发光时参考 examples/salt-brick/，用 validate.py 同时校验 Schema 和状态引用。
2. 根据用户需求选择独立输出目录。若已存在，先检查内容。保留 SDK 的原始示例；在新目录中修改副本。
3. 修改 manifest.json 的 id、name 和版本，并同步更新方块 ID 的命名空间及文件名。保持已发布内容的稳定 ID，除非用户要求迁移。
4. 只使用草案中有定义的字段。若需求需要事件、WASM 或其他未定义接口，列出缺失能力，说明已完成的部分。不要自行发明接口或改变 Schema 来让作品通过校验。
5. 从 SDK 根目录运行 README 的校验步骤，把示例路径换成实际输出目录。报告路径、包 ID、校验结果与未验证项目。仓库中可按 [game.md](game.md) 使用受信目录打包，运行 pnpm test:packages 复验内置样例。玩家自行安装尚未开放。

物品、合成、加工或初始配置按 [workshop.md](workshop.md) 制作。用带声明依赖的包组合在宿主验证。单独运行 validate.py 只证明清单与方块通过。

界面扩展按 README 的「声明式游戏界面 UI 1」操作。使用独立副本，面板参考 examples/trail，主题参考 examples/pine，运行 validate_ui.py。区分宿主授予的绑定和包内定义，保留原示例，不能把内置示例运行结果算作新包已加载。
