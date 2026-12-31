# 可玩根包草案

构建宿主通过 `CV_GAME_CONFIG` 指定仓库相对路径的 JSON 对象。键是可通过 `?profile=键` 选择的受信配置名。每项提供 `root` 包 ID、`roots` 版本约束表和 `packages` 目录列表。仅构建者能指定目录，尚未开放玩家安装。宿主按文件内容计算 SHA-256，经依赖解析后才创建会话。可玩根必须在 roots 中。

根目录的 game.json 选择 [初始物品与工作站](workshop.md) 的 start、世界 template、出生策略 spawn（land 搜索陆地，template 使用模板坐标）和 modes（creative、survival 的子集）。引用只能来自本包或直接依赖。模板定义来自 data/worldgen.json。actor 用每格 1024 单位表示 half 半宽 1–512、height 高 2–4096、eye 眼高 1 至身高减一，reach 触及距离为 0.1–32 格。无效引用、缺失出生坐标、越界或不支持的模式均拒绝开局。

宿主选择模式，仅创造模式允许编辑地形和飞行。命令必须带当前会话的 epoch，过期返回 stale，交易失败返回 rejected 且不提交候选状态。切换世界时关闭旧会话。epoch 不是 Mod 权限凭据。旧 UI 和存档字段 kiln 表示当前工作站。

## 地表与外观

当前可玩窗口支持 Terrain 起始维度。模板选择起始实例，实例 salt 与种子异或。build 数组给出创造物品的优先顺序，其他带 places 的物品按稳定 ID 追加。放置先尝试将 facing 调整到目标面，若组合未声明则保留 places 的完整状态。网格颜色、发光和碰撞均从方块声明取得。

layers 指定 top、fill、base 和 liquid 的方块 ID，depth 为地表向下深度 1–64，fillDepth 为填充深度 0–depth。surfaces 是有序 [生成器材料名, 方块 ID] 列表，未匹配时使用 top。可选 landmarks 最多 128 条，出生区块留空。按顺序匹配相对区块 chunk [dx,dz] 或陆地散布 scatter [a,b,n,k]，后者选择绝对区块坐标满足 (ax+bz) mod n 小于 k 的区块。每条包含至多 64 个 parts，每项为 [相对区块中心地面上方的偏移, 正尺寸, 方块 ID]，不得越出区块，纵向限制为 [-64,64)。近景、远景和碰撞读取同一份定义。

## UI 1 与语言

宿主只把工坊绑定授予选定根包的 ui/panels.json（兼容 ui.json）。inventory 允许 backpack、chest、grid 槽组与 craft、recipes 按钮，container 允许 kiln 槽组、progress 进度与 collect 按钮。四个槽组各出现一次。旧版替换字段指向宿主授予的背包角色，仍需独立替换授权。根包可提供 ui/theme.json，玩家选定主题最后覆盖。附加数据包请求面板或主题会被拒绝。

每包可提供 localization/zh-CN.json 与 en-US.json，值为纯文本，缺译回退中文。item_ 加本包物品短名定义名称，hint_ 开头的提示在展开配方时显示。根包可在库存面板引用更多提示，在加工面板定义标题与说明。未授予的绑定拒绝挂载。切换世界时销毁面板和回调。
