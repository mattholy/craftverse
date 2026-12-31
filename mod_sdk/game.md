# 可玩根包草案

可选的世界环境和交互规则见[模拟草案](simulation.md)。

构建宿主通过 `CV_GAME_CONFIG` 指定仓库相对路径的 JSON 对象。键是可通过 `?profile=键` 选择的受信配置名。每项提供 `root` 包 ID、`roots` 版本约束表和 `packages` 目录列表。仅构建者能指定目录，尚未开放玩家安装。宿主按文件内容计算 SHA-256，经依赖解析后才创建会话。可玩根必须在 roots 中。

根目录的 game.json 选择 [初始物品与工作站](workshop.md) 的 start、世界 template、出生策略 spawn（land 搜索陆地，template 使用模板坐标）和 modes（creative、survival 的子集）。引用只能来自本包或直接依赖。模板定义来自 data/worldgen.json。actor 用每格 1024 单位表示 half 半宽 1–512、height 高 2–4096、eye 眼高 1 至身高减一，reach 触及距离为 0.1–32 格。无效引用、缺失出生坐标、越界或不支持的模式均拒绝开局。

宿主选择模式，创造模式可飞行和即时编辑，生存模式按[生存数据草案](survival.md)采集和放置。命令必须带当前会话的 epoch，过期返回 stale，交易失败返回 rejected 且不提交候选状态。切换世界时关闭旧会话。epoch 不是 Mod 权限凭据。旧 UI 和存档字段 kiln 表示当前工作站。

## 地表与外观

当前可玩窗口支持 Terrain 起始维度。模板选择起始实例，实例 salt 与种子异或。build 数组给出创造物品的优先顺序，其他带 places 的物品按稳定 ID 追加。放置先尝试将 facing 调整到目标面，若组合未声明则保留 places 的完整状态。网格颜色、发光和碰撞均从方块声明取得。

layers 指定 top、fill、base 和 liquid 的方块 ID，depth 为地表向下深度 1–64，fillDepth 为填充深度 0–depth。surfaces 是有序 [生成器材料名, 方块 ID] 列表，未匹配时使用 top。可选 landmarks 最多 128 条，出生区块留空。按顺序匹配相对区块 chunk [dx,dz] 或陆地散布 scatter [a,b,n,k]，后者选择绝对区块坐标满足 (ax+bz) mod n 小于 k 的区块。每条包含至多 64 个 parts，每项为 [相对区块中心地面上方的偏移, 正尺寸, 方块 ID]，不得越出区块，纵向限制为 [-64,64)。近景、远景和碰撞读取同一份定义。

## UI 1 与语言

宿主只把工坊绑定授予选定根包的 ui/panels.json（兼容 ui.json）。inventory 允许 backpack、chest、grid 槽组与 craft、recipes 按钮，container 允许 kiln 槽组、progress 进度与 collect 按钮。四个槽组各出现一次。旧版替换字段指向宿主授予的背包角色，仍需独立替换授权。根包可提供 ui/theme.json，玩家选定主题最后覆盖。附加数据包请求面板或主题会被拒绝。

每包可提供 localization/zh-CN.json 与 en-US.json，值为纯文本，缺译回退中文。item_ 加本包物品短名定义名称，hint_ 开头的提示在展开配方时显示。根包可在库存面板引用更多提示，在加工面板定义标题与说明。slot_1、slot_2 等键可按显示顺序指定加工输入格的名称，缺省使用通用原料标签。未授予的绑定拒绝挂载。切换世界时销毁面板和回调。

## 交互与后续扩展

已接入的本地交互由宿主绑定存档世界，以会话内不透明 actor 指代当前玩家。宿主按视线生成版本 1 事件，带 epoch、request、world、instance、actor、position、face、目标 StateRef（target）、区块 revision 和 command（dig 或 place 物品 ID）。宿主只接收当前未消费事件，重查模式、射线、触及距离、目标和放置空间。成功返回 ok，采集中为 working，工具不符为 denied，错世界、错实例、修改事件、已消费、进入下一步或目标变化为 stale，物理检查不通过为 rejected。失败不修改区块、光照或物品。事件不落盘。当前 request_edit 和 commit_edit 仅限宿主，数据包不能自行发起玩家操作。

以下字段是后续设计，尚不能写入现行包。引用均按本包和直接依赖解析。宿主保留身份、配额、随机数和事务提交权。

| 系统 | 包可声明的内容 | 状态与提交边界 | 必测反例 |
| --- | --- | --- | --- |
| P12 实体 | 类型 ID、组件白名单、碰撞盒、受控行为、群系和光照条件、上限、掉落引用 | 包提供类型，宿主分配个体 ID，按世界实例保存组件及睡眠状态，加载时先核验类型与预算 | 缺类型、越界组件、远区重复生成或未经授权的行为 |
| P13 信号 | 端口、方向、强度范围、事件版本、延迟、允许的状态迁移 | 宿主为已授权订阅者签发目标事件，按实例持久化队列与计时器，提交前复查目标版本、写权限和预算 | 跨维、失效目标、强度溢出、回调异常或循环不得留下部分命令 |

实验性 Mod ABI 1 的钟示例仍走原有受限接口。新版信号回调须单独协商版本和能力。回归用 cargo test --locked -p craftverse-engine --test mods 和 cargo test --locked -p craftverse-session intents_are。

## 附加包回归

仓库样例 examples/bay 在独立目录声明 bay:brick 和配方，仅依赖 craftverse。用一份岩石和一份泥土合成，创造栏可按 bay:brick 搜索。其抛光状态只有朝东组合，发光 6，完整碰撞。它和 craftverse:brick 分别存储。

在仓库根目录运行以下命令。配置只用于受信样例，正式构建不带测试配置。

```sh
export CV_GAME_CONFIG=tests/fixtures/games.json
pnpm build
node scripts/session.mjs
pnpm exec playwright test tests/packages.spec.js --workers=1
```

bay 与 reverse 配置的包输入顺序相反。missing 故意缺少依赖。浏览器验证材料扣除、显示颜色、移动受阻、存档状态、坏包隔离与重开。无窗口回放与同一 WASM 逐项对照背包、编辑、包锁、玩家和拒绝结果。

## 独立根包回归

examples/salt-coast 是从 salt-brick 复制出的完整独立样例，两者共用 coast 命名空间，分别使用。沿用上面的构建命令，选择 `?profile=coast`，新建种子 42 的创造世界。模板指定出生坐标，其他种子需重新核对地面高度。把盐晶放入合成格，消耗三份得到海盐砖与包纸。把剩余盐晶移回背包，向单槽压盐机放两份，恢复运行三步后取出第二块砖。

浏览器只为此会话加载 coast 数据模块。工坊、主题、地表、物品、状态和语言都在样例目录中。正式游戏和独立世界可以分别重开，已有存档优先按包锁选取内容。无窗口和 WASM 回放还检查缺模板、越权字段、未声明依赖和不支持的模式。

## 群系方块绑定 1

在 data/worldgen.json 的 biomes 条目中添加可选的 paint。top 是地表方块 ID，plant 和 ore 可分别填写 [方块 ID, 间隔]，间隔为 1–65535 的整数，表示按种子和绝对坐标抽中一列的平均间距。植被仅在干地并避开出生区块，矿物在地表下第二格。structure 可引用本文件或直接依赖中 structures 条目的 id。所有方块均使用注册的初始状态，引用只能属于自己或直接依赖。维度最多绑定 256 个群系。

structures 数组中每项含 id 和 parts。每段为 [偏移, 尺寸, 方块 ID 或 null]，null 表示挖空。以稳定候选点为中心，水平两轴都在 [-3,3] 内，高度偏移在 [-32,31] 内，最多 32 段、合计最多 2048 格。整个目录最多 128 个结构。引用缺失、重复、越界或超过预算时拒绝整组包。无 paint 的旧包沿用原生成规则。含绑定的世界分别保存采样算法和设置、世界配方版本、包锁及内容摘要。

### 模板内旅行（实验）

根包可在 game.json 声明 `"travel": ["shoal:reef", "shoal:sky"]`。列表含起始实例，不能重复，其他实例须指向同一模板的 Cavern 或 Islands。缺省关闭。地图只能请求已声明的目标 ID，不能指定坐标。宿主按世界种子和实例盐生成落点，记住每名玩家上次离开的位置与活动步数，暂停离开的区域。首次进入找不到安全平台或返回点附近无净空时拒绝，原区域不变。行囊随人，掉落实体和地图按实例隔离。扩展包不能越权修改根包的可达列表。

陆地、深界地板和浮岛表面使用相同的 paint。河湖和海洋可用 top 指定水面覆盖，ore 落在床面下方两格，未指定覆盖沿用根包流体。根包可在 layers 中启用 caves，在玩家附近按高度分段生成地下空腔，洞穴 paint.top 指定洞底衬层。洞穴不生成地表植被和结构。layers.surfaces 中的 Lava 决定有熔岩面的维度用哪种方块填充，缺省沿用 liquid。旧包未声明 caves 时仍使用原来的固定厚度。

根包可另设 `returnGate`，值是本包或直接依赖的已注册方块。站在该方块上离开时，返回点绑定脚下的门。返回前宿主核对门是否仍存在和周边净空，门失效时保留当前位置。用户可在失败后明确选择实例的初始入口重新尝试。目的地始终受 travel 白名单限制。普通离开仅记录位置，没有造门要求。

### 客户端合成音效（实验）

受信包可在 `ui/sounds.json` 中声明 `{"format":1,"sounds":{"island:click":1450},"events":{"place":"island:click"}}`。声音 ID 只接受本包命名空间和小写本地名。值是噪声滤波截止频率（80 到 8000 整数 Hz），包不能执行脚本、请求 URL 或提高主音量。事件可选 step、place、wind。世界锁内包按低到高优先级应用，后者覆盖前者，缺失或非法引用跳过，无匹配时使用宿主合成音。切换世界重新解析，旧音源销毁。浏览器禁止自动播放时需先与页面交互。参照 bay 和 salt-coast，运行 `pnpm test:packages`。
