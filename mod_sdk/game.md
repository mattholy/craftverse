# 可玩根包草案

构建宿主通过 `CV_GAME_CONFIG` 指定仓库相对路径的 JSON 对象。键是可通过 `?profile=键` 选择的受信配置名。每项提供 `root` 包 ID、`roots` 版本约束表和 `packages` 目录列表。仅构建者能指定目录，尚未开放玩家安装。宿主按文件内容计算 SHA-256，经依赖解析后才创建会话。可玩根必须在 roots 中。

根目录的 game.json 选择 [初始物品与工作站](workshop.md) 的 start、世界 template、出生策略 spawn（land 搜索陆地，template 使用模板坐标）和 modes（creative、survival 的子集）。引用只能来自本包或直接依赖。模板定义来自 data/worldgen.json。actor 用每格 1024 单位表示 half 半宽 1–512、height 高 2–4096、eye 眼高 1 至身高减一，reach 触及距离为 0.1–32 格。无效引用、缺失出生坐标、越界或不支持的模式均拒绝开局。

宿主选择模式，仅创造模式允许编辑地形和飞行。命令必须带当前会话的 epoch，过期返回 stale，交易失败返回 rejected 且不提交候选状态。切换世界时关闭旧会话。epoch 不是 Mod 权限凭据。旧 UI 和存档字段 kiln 表示当前工作站。
