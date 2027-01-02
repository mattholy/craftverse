# 可玩根包草案

可选的世界环境和交互规则见[模拟草案](simulation.md)。

构建宿主通过 `CV_GAME_CONFIG` 指定仓库相对路径的 JSON 对象。键是可通过 `?profile=键` 选择的受信配置名。每项提供 `root` 包 ID、`roots` 版本约束表和 `packages` 目录列表。仅构建者能指定服务器本机的目录。服主还可在面板安装纯数据包。宿主按文件内容计算 SHA-256，经依赖解析后才创建会话。可玩根必须在 roots 中。

根目录的 game.json 选择 [初始物品与工作站](workshop.md) 的 start、世界 template、出生策略 spawn（land 搜索陆地，template 使用模板坐标）和 modes（creative、survival 的子集）。引用只能来自本包或直接依赖。模板定义来自 data/worldgen.json。actor 用每格 1024 单位表示 half 半宽 1–512、height 高 2–4096、eye 眼高 1 至身高减一，reach 触及距离为 0.1–32 格。无效引用、缺失出生坐标、越界或不支持的模式均拒绝开局。

`actor` 可选 `sprintSpeed`（79–210，默认 110）、`crouchSpeed`（1–77，默认 32）和 `crouchHeight`（2 到站立高度，默认身高的 5/6 向下取整，最小 2）。速度以每秒 60 步、每步 1/1024 格计，步行速度为 78。三个字段均须为整数，越界拒绝开局。下蹲时碰撞高度和眼高一起降低，头顶受阻时保持蹲姿。下蹲优先于奔跑，飞行时改为下降。单机和联机均由宿主计算速度与站立空间，客户端只提交按键状态。

根包还可以在 `actor` 中指定趴下时的 `crawlHeight`（整数，2 到下蹲高度，最多 1024）和 `crawlSpeed`（整数，1 到下蹲速度）。默认高度 614、速度 16，分别取不超过该包下蹲高度和下蹲速度的值。越界拒绝开局。趴下优先于下蹲和奔跑，眼高随碰撞箱等比降低，趴下时不能起跳。离开低矮通道前，切换下蹲或站立需要有足够的空间。飞行和水中不主动趴下。宿主通过 `step_input` 的位 16 接收趴下状态，联机输入的 `crawl` 是可选布尔值，缺省为关。

宿主选择模式，创造模式可飞行和即时编辑，生存模式按[生存数据草案](survival.md)采集和放置。命令必须带当前会话的 epoch，过期返回 stale，交易失败返回 rejected 且不提交候选状态。切换世界时关闭旧会话。epoch 不是 Mod 权限凭据。旧 UI 和存档字段 kiln 表示当前工作站。

## 独立服安装包

独立服安装的 `.cvpack` 使用 ZIP 存储或 Deflate 压缩，根目录必须有 [Manifest V1](cvpack.md) 的 `manifest.cv.json` 和清单所指的图标。面板目前一次安装一种载荷，同一包 ID 可并存同一类型的多个版本。每个世界只选其中一个版本，安装新版不改变已有选择。游戏仓库中的受信目录供构建和回归测试使用，不能直接压缩安装。制作独立服包时按下列结构准备原始文件，再将目录内的文件打包为 `<id>-<X.Y.Z>.cvpack`。GitHub 直装按[正式 Release 和 dist 分支约定](README.md#通过-github-发布)发布。SDK 的 `cvpack.py` 目前只生成客户端界面、主题与辉光包。

- **模组** 可以在现有内容上扩展，也可提供完整的独立世界。bay（主仓库 `tests/fixtures/packs/bay/manifest.json`） 依赖官方基础模组。salt-coast（主仓库 `tests/fixtures/packs/salt-coast/game.json`） 通过 `game.json` 提供独立内容，创建世界时单独选择 `coast`。外部包填写 `"type": ["mod"]`。独立服仅接受声明式玩法数据，拒绝纯界面模组和脚本。
- **材质包** 外部包填写 `"type": ["resource"], "resources": ["textures"]`。将方块配色写入 `resources/resource.json`，例如 `{"id":"isle:resource:dawn","version":"1.0.0","colors":{"coast:block:crust":[20,70,128]}}`。清单 ID 和版本须与配色的命名空间和版本一致。每个颜色分量为 0 到 255 的整数，所有目标方块必须已在世界注册。列表上方覆盖下方，默认材质固定在最底部。
- **光影包** 外部包填写 `"type": ["resource"], "resources": ["shader"]`。每个世界最多选择一个光影包。`resources/effects.json` 可声明 `{"passes":[{"op":"bloom","input":"color","output":"glow"}]}`。仅运行宿主提供的辉光程序。强度保存在玩家本机，不写入包或服务器清单。

服主与玩家可从本地或公开 GitHub 地址安装，见主仓库 `server/README.md` 的「模组与资源包」。浏览器检查 ZIP 路径、重复项、大小、压缩方式和 CRC，服务端独立验证解包后的数据、依赖和引用。文件内容参与摘要，保留原始换行。安装不会自动启用，也不授予脚本或界面权限。更改模组前先停止该世界，服务器会验证已有存档能否用新组合恢复。选包窗口的确认仅写入草稿，提交世界配置后生效。详见[世界选择与生命周期通知](cvpack.md#世界选择与生命周期通知)。

在仓库根目录运行 `pnpm test:panel` 和 `pnpm test:multiplayer`，复验本地与模拟 GitHub 安装、缺包拒绝、切换世界、材质优先级、独立辉光设置和重连。

## 地表与外观

在 data/worldgen.json 的 Terrain 维度中可设置整数 `foothills`（0–64，单位为格）。它控制低地丘陵和山坡褶皱的起伏幅度，0 或省略表示关闭。强度随侵蚀场、海岸、河谷和主山系过渡，出生位置不参与高度计算。启用时陆地的温度和群系变化场也会加入局部扰动。该选项在其他维度必须为 0 或省略。越界、非整数或维度不匹配会拒绝加载。见 shoal:dimension:shore 示例。

起始维度可以使用 Terrain、Cavern 或 Islands。模板选择起始实例，实例 salt 与种子异或。build 数组给出创造物品的优先顺序，其他带 places 的物品按稳定 ID 追加。放置先尝试将 facing 调整到目标面，若组合未声明则保留 places 的完整状态。网格颜色、发光和碰撞均从方块声明取得。

layers 指定 top、fill、base 和 liquid 的方块 ID，fillDepth 为表土厚度 0–64 格。岩体延伸到维度下边界，旧字段 depth 不再限制厚度或挖掘。surfaces 是有序 [生成器材料名, 方块 ID] 列表，未匹配时使用 top。可选 landmarks 最多 128 条，出生区块留空。按顺序匹配相对区块 chunk [dx,dz] 或陆地散布 scatter [a,b,n,k]，后者选择绝对区块坐标满足 (ax+bz) mod n 小于 k 的区块。每条包含至多 64 个 parts，每项为 [相对区块中心地面上方的偏移, 正尺寸, 方块 ID]，不得越出区块，纵向限制为 -64,64)。近景、远景和碰撞读取同一份定义。

根包还可使用第三种地标选择器 `cluster`。它与 `chunk`、`scatter` 互斥，按声明顺序取第一个匹配区块的规则。示例见 [shoal（主仓库 `tests/fixtures/packs/shoal/game.json`）。参数 `salt` 为无符号 32 位整数，`scale` 为 16–512 格的密度变化尺度，`attempts` 为每区块 1–8 个候选，`ground` 为允许的地表方块 ID。仅在起始维度的干燥地面生成。使用相同种子、盐值和坐标可复现密度及位置，区块加载次序不影响结果。候选之间的水平包围盒不重叠，超出区块的候选不生成。位置以候选地面为基准，可选 `variants` 提供至多 3 组与 `parts` 格式相同的备选形状。每种形状都须包含部件，最大部件数乘尝试次数不得超过 64。引用未注册方块、混用选择器、尺寸或参数越界都会拒绝开局。远处可简化几何，近区和碰撞按完整部件生成。

## UI 1 与语言

宿主只把工坊绑定授予选定根包的 ui/panels.json（兼容 ui.json）。inventory 允许 backpack、chest、grid 槽组与 craft、recipes 按钮，container 允许 kiln 槽组、progress 进度与 collect 按钮。开局配置启用个人容器时四个槽组各出现一次。关闭时只允许 backpack 与 grid 各一次，不能绑定加工或领取操作。旧版替换字段指向宿主授予的背包角色，仍需独立替换授权。根包可提供 ui/theme.json，玩家选定主题最后覆盖。附加数据包请求面板或主题会被拒绝。

工作台沿用根包的物品名称、图标和主题。包通过 [blockUses](workshop.md#使用方块) 声明合成用途即可使用宿主工作台面板。宿主在取得目标访问权后才为当前操作者提供背包、九格、光标、产物和配方书的[受限操作](simulation.md#工作台个人操作)。这些临时绑定仅在工作台内有效，不能通过 UI 1 声明常驻槽组、给附加包授予其他玩家库存或直接发送命令。

每包可提供 localization/zh-CN.json 与 en-US.json，值为纯文本，缺译回退中文。item_ 加本包物品短名定义名称，hint_ 开头的提示在展开配方时显示。根包可在库存面板引用更多提示，在加工面板定义标题与说明。slot_1、slot_2 等键可按显示顺序指定加工输入格的名称，缺省使用通用原料标签。未授予的绑定拒绝挂载。切换世界时销毁面板和回调。

## 主液体与水源

受信根包在 game.json 里指定 `layers.liquid` 和 `fluid`，需要同时配置气候时钟。例如 `"fluid":{"volume":8,"interval":12,"renewable":true}`。满量 volume 为 2–16，更新间隔 interval 为 1–600 个模拟步。省略 renewable 时维持有限液量，每次扩散从原格扣量。

开启 renewable 时主液体须为无碰撞、无下落行为的单状态立方体，不能是设备、机关、作物或传送入口，否则拒绝加载。放置的满格持续供水。先向下流，再向四周逐格衰减。非源流失去供给后消退，不能用整桶收取。同层至少两个正交相邻的源格可将流动格补为源格，要求下方为完整实心方块或另一源格。天然未扰动的液体按源格判断，取走后激活相邻源格。没有开启全图流体扫描。

每个世界实例保留最多 512 个活动格，每次轮转最多 32 格，未加载的区域不参与扩散。达到上限时暂停新增，主动放置失败不扣物品。存档保留活动格位置、液量与处理顺序。附加包可以使用主液体，不能改写根包的流体配置。

### 双液体接触

启用 renewable 的受信根包可在 fluid 中增加一条 contact 规则。以下示例中的方块由包自行提供。

```json
{
  "other": "bay:block:resin",
  "volume": 4,
  "interval": 48,
  "source": "bay:block:amber",
  "stream": "bay:block:pebble",
  "downward": "bay:block:crust"
}
```

other 是另一种液体，要求与主液体相同的形态。它有独立的满量、时钟和同样的活动格预算。放置的源格持续供给，流动格不能自动变成源格，不能装桶。主液体从上面或侧面接触 other 时，源格变成 source，流动格变成 stream。other 向下流入主液体时，只在下方主液体的位置生成 downward。侧面与上方优先。产物使用初态，目标有角色或生物占据时跳过凝固，待后续流体更新重试。

引用须来自根包或直接依赖。两种液体必须不同，产物须为不下落的完整实心立方体。不能指定设备、机关、作物或传送入口。非法引用、越界参数、关闭 renewable 时配置接触规则、存档中液量越界或同一坐标重复，均拒绝加载。

运行 `cargo test --locked -p craftverse-session --lib -- renewable_ materials::fluid_tests two_liquids_cross_seams`。官方包验证源格再生、断水、桶取放、三种接触产物和角色占据。bay 的砖可用作补水支撑。独立包 shoal 使用本包的盐水、树脂和盐壳，覆盖跨区流动、接触、重开和非法配置。有限液体用例单独验证未开启 renewable 时的液量守恒。

## 交互与后续扩展

已接入的本地交互由宿主绑定存档世界，以会话内不透明 actor 指代当前玩家。宿主按视线生成版本 1 事件，带 epoch、request、world、instance、actor、position、face、目标 StateRef（target）、区块 revision 和 command（dig 或 place 物品 ID）。宿主只接收当前未消费事件，重查模式、射线、触及距离、目标和放置空间。成功返回 ok，采集中为 working，工具不符为 denied，错世界、错实例、修改事件、已消费、进入下一步或目标变化为 stale，物理检查不通过为 rejected。失败不修改区块、光照或物品。事件不落盘。当前 request_edit 和 commit_edit 仅限宿主，数据包不能自行发起玩家操作。

以下字段是后续设计，尚不能写入现行包。引用均按本包和直接依赖解析。宿主保留身份、配额、随机数和事务提交权。

| 系统 | 包可声明的内容 | 状态与提交边界 | 必测反例 |
| --- | --- | --- | --- |
| P12 实体 | 类型 ID、组件白名单、碰撞盒、受控行为、群系和光照条件、上限、掉落引用 | 包提供类型，宿主分配个体 ID，按世界实例保存组件及睡眠状态，加载时先核验类型与预算 | 缺类型、越界组件、远区重复生成或未经授权的行为 |
| P13 信号 | 端口、方向、强度范围、事件版本、延迟、允许的状态迁移 | 宿主为已授权订阅者签发目标事件，按实例持久化队列与计时器，提交前复查目标版本、写权限和预算 | 跨维、失效目标、强度溢出、回调异常或循环不得留下部分命令 |

实验性 Mod ABI 1 的钟示例仍走原有受限接口。新版信号回调须单独协商版本和能力。回归用 cargo test --locked -p craftverse-engine --test mods 和 cargo test --locked -p craftverse-session intents_are。

## 附加包回归

仓库测试包 `tests/fixtures/packs/bay` 在独立目录声明 bay:block:brick、bay:item:brick 和配方，仅依赖 craftverse。用一份岩石和一份泥土合成，创造栏可按 bay:item:brick 搜索。其抛光状态只有朝东组合，发光 6，完整碰撞。它和 craftverse:block:bricks 分别存储。

在仓库根目录运行以下命令。配置只用于受信样例，正式构建不带测试配置。

```sh
export CV_GAME_CONFIG=tests/fixtures/games.json
pnpm build
node scripts/session.mjs
pnpm exec playwright test tests/packages.spec.js --workers=1
```

bay 与 reverse 配置的包输入顺序相反。missing 故意缺少依赖。浏览器验证材料扣除、显示颜色、移动受阻、存档状态、坏包隔离与重开。无窗口回放与同一 WASM 逐项对照背包、编辑、包锁、玩家和拒绝结果。

## 独立根包回归

`tests/fixtures/packs/salt-coast` 是从 salt-brick 复制出的完整独立样例，两者共用 coast 命名空间，分别使用。沿用上面的构建命令，选择 `?profile=coast`，新建种子 42 的创造世界。模板指定出生坐标，其他种子需重新核对地面高度。把盐晶放入合成格，消耗三份得到海盐砖与包纸。把剩余盐晶移回背包，向单槽压盐机放两份，恢复运行三步后取出第二块砖。

浏览器只为此会话加载 coast 数据模块。工坊、主题、地表、物品、状态和语言都在样例目录中。正式游戏和独立世界可以分别重开，已有存档优先按包锁选取内容。无窗口和 WASM 回放还检查缺模板、越权字段、未声明依赖和不支持的模式。

## 群系方块绑定 1

在 data/worldgen.json 的 biomes 条目中添加可选的 paint。top 是地表方块 ID，plant 和 ore 可分别填写 [方块 ID, 间隔]，间隔为 1–65535 的整数，表示按种子和绝对坐标抽中一列的平均间距。植被仅在干地并避开出生区块，矿物在地表下第二格。structure 可引用本文件或直接依赖中 structures 条目的 id。所有方块均使用注册的初始状态，引用只能属于自己或直接依赖。维度最多绑定 256 个群系。

开启 `wild` 后，裸岩露头会使局部陡坡判定阈值在声明值的 78%–122% 内连续变化，普通陆地交界处的湿度和群系变体也会有小尺度变化。两者均由种子和坐标决定。

在 Terrain 维度的地表规则里可选填 `paint.steep`，值为 `[方块 ID, 最小坡度百分比]`。坡度必须是 1–65535 的整数，100 表示水平每米升高一米。用 X、Z 两轴各前后 4 格取整前的自然地面高度做中心差分（海域取海平面），取坡度向量的长度。达标的干地使用此方块覆盖 top，并跳过该列的 plant。水下、洞穴和其他维度不使用该规则。矿物、结构、地形高度与已有编辑不变。无效数值、未注册或越权的方块引用会拒绝加载。见 dune:biome:ridge 示例。

structures 数组中每项含 id 和 parts。每段为 [偏移, 尺寸, 方块 ID 或 null]，null 表示挖空。以稳定候选点为中心，水平两轴都在 [-3,3] 内，高度偏移在 [-32,31] 内，最多 32 段、合计最多 2048 格。整个目录最多 128 个结构。引用缺失、重复、越界或超过预算时拒绝整组包。无 paint 的旧包沿用原生成规则。含绑定的世界分别保存采样算法和设置、世界配方版本、包锁及内容摘要。

### 多维地形配方（实验）

每个 `dimensions` 条目独立声明 `algorithm` 与半开区间 `bounds: [最低 Y, 最高 Y + 1]`。可玩模板可以从 Terrain、Cavern 或 Islands 起步，或用不同实例盐复用同一配方。Empty 仅供采样。可选参数控制内置算法，不运行包提供的地形脚本。每个可玩维度的高度上限是 16384 格，端点的绝对值小于 2²⁹。超出预算、算法与参数不匹配、未知字段、无效区间和未声明依赖的方块均拒绝加载，无法找到安全地面时拒绝进入。

- Cavern 必填 `lava_level`，距下界至少 100 格，距排他上界至少 240 格，不能开启降水。可填 `"vaults": {"scale": 360, "tiers": 4, "crust": 5}`。水平尺度为 64–2048 格，洞层数为 1–8，海面以上每层至少预留 48 格。顶部和底部的基岩最大厚度为 1–16 格。缺省时按海面以上高度的四分之一取水平尺度（96–512），每 360 格取一层（1–8），最大基岩厚度为 5。
- Cavern 的群系可选填 `cavern`，如 `{"climate":[400,0,0],"form":"Grove"}`。温度、湿度目标在 −1000 到 1000 之间，偏移量在 0 到 1000 之间，三项必须为整数。先按原有区间和优先级筛选，将温度差、湿度差和偏移量的平方和最小者作为候选，完全平手时才按权重抽取。同优先级中无目标点的规则用作后备。仅接受 `habitat: "Cavern"` 且只可注入洞穴维度。
- `form` 取 `Ridges`、`Valley`、`Grove` 或 `Columns`，分别代表岩脊、谷地、林地台地和柱状熔岩地貌。可选 `patch` 和 `shore` 为地表斑块和沿岸材料。维度的 `materials` 额外支持 Blackstone、SoulSoil 和 Magma。局部岩层和沿岸沉积物保留各自材料，`paint.top` 只覆盖主表层。高层平台使用相同地质规则。洞穴地形版本为 4。装饰配置见[洞穴植被与附着物](cavern.md)。
- Islands 可填 `"archipelago": {"center_y": 0, "radius": 256, "void_radius": 960, "spacing": 480, "heights": [-310, 325]}`。原点地表高度为 center_y。主岛半径参数为 32–4096 格，外围岛起始半径至少为其 1.5 倍，岛群间距参数为 96–8192 格。heights 是外围岛的基准高程区间，允许两端相同，真实表面会随地形起伏。基准高程和中心高度都要为下方留出 4 格、上方留出 2 格。缺省用高度区间的中点和约 20%–80% 高度带，三个水平参数依次为 192、768、384。
- 两类维度可设置 `materials`，例如 `[["Bedrock","shoal:block:crust"],["CavernRock","shoal:block:salt_brick"],["Lava","shoal:block:brine"]]`。每对是材料名和本包或直接依赖的方块 ID，材料名不可重复。洞穴使用 Bedrock、CavernRock、Basalt、Lava，浮岛使用 Starstone，群系可另选 surface。主地表的 paint.top 优先，其余依次查维度材料、根包 layers.surfaces，最后回退到根包的 base（岩体）、liquid（岩浆）或 top（表面）。两端的天然基岩几何受到挖掘保护，即使映射为其他方块也不改变。

世界通过 `package:world:name` 引用，每条世界记录指定维度配方 `dimension` 和种子盐 `salt`。包可在 data/worldgen.json 顶层的 `worlds` 数组中声明可复用世界。模板在 `imports` 数组中列出要导入的完整世界 ID。内联 `instances` 只能声明模板所属包的世界。宿主先收集声明再解析导入，同一模板内的重复 ID、伪造命名空间、缺失依赖和未声明的导入都会导致加载失败。

云礁样例（主仓库 `tests/fixtures/packs/aerie/data/worldgen.json`） 在 `worlds` 中声明 `{"id":"aerie:world:reef","dimension":"aerie:dimension:drift","salt":42}`。要在官方模板中使用它，根包清单在 dependencies 中加入 `"aerie": "=0.1.0"`，模板添加 `"imports":["aerie:world:reef"]`，根包的 travel 加入 `"aerie:world:reef"`。默认游戏不启用此样例。运行 `cargo test --release -p craftverse-session window::relief` 可复现进入云礁、挖掘、存档重开、返回，以及不加载官方包时从 shoal 浮岛和洞穴分别开局的用例。

### 模板内旅行（实验）

根包可在 game.json 声明 `"travel": ["shoal:world:inlet", "shoal:world:clouds"]`。列表含起始实例，不能重复，其他实例须指向同一模板的 Terrain、Cavern 或 Islands。缺省关闭。地图只能请求已声明的目标 ID，不能指定坐标。宿主按世界种子和实例盐生成落点，记住每名玩家上次离开的位置与活动步数，暂停离开的区域。首次进入找不到安全平台或返回点附近无净空时拒绝，原区域不变。行囊随人，掉落实体和地图按实例隔离。扩展包不能越权修改根包的可达列表。

陆地、深界地板和浮岛表面使用相同的 paint。河湖和海洋可用 top 指定水面覆盖，ore 落在床面下方两格，未指定覆盖沿用根包流体。根包可在 layers 中启用 caves，在玩家附近按高度分段生成地下空腔，洞穴 paint.top 指定洞底衬层。洞穴不生成地表植被和结构。layers.surfaces 中的 Lava 决定有熔岩面的维度用哪种方块填充，缺省沿用 liquid。未开启 caves 时地表以下同样完整填到底部。旧字段 `layers.depth` 已失效，生成和挖掘均以维度边界为准。深层采用单一材料压缩存储，随玩家移动在附近展开矿脉、洞壁和地下水细节。

根包可另设 `returnGate`，值是本包或直接依赖的已注册方块。站在该方块上离开时，返回点绑定脚下的门。返回前宿主核对门是否仍存在和周边净空，门失效时保留当前位置。用户可在失败后明确选择实例的初始入口重新尝试。目的地始终受 travel 白名单限制。普通离开仅记录位置，没有造门要求。

### 客户端合成音效（实验）

受信包可在 `ui/sounds.json` 中声明 `{"format":1,"sounds":{"island:sound:click":1450},"events":{"place":"island:sound:click"}}`。声音 ID 只接受本包命名空间和小写本地名。值是噪声滤波截止频率（80 到 8000 整数 Hz），包不能执行脚本、请求 URL 或提高主音量。事件可选 step、place、wind。世界锁内包按低到高优先级应用，后者覆盖前者，缺失或非法引用跳过，无匹配时使用宿主合成音。切换世界重新解析，旧音源销毁。浏览器禁止自动播放时需先与页面交互。参照 bay 和 salt-coast，运行 `pnpm test:packages`。

### 受限动作（实验）

受信包可在 `ui/actions.json` 声明 `{"format":1,"actions":[{"id":"coast:action:pack","label":"action_pack","intent":"inventory"}]}`。每包最多 8 个，文件最多 4096 个字符。本地化标签按包内语言表查找。只允许请求 inventory（打开背包）或 hud（切换显示），无任意命令、读档或键盘监听权限。名称越界、重复 ID、标签缺失或未知意图将停用整组。仅限当前世界锁内的包，按键默认为空。玩家在暂停设置中分配字母、中键、手柄标准键并保存，清空绑定即可撤销，冲突时拒绝保存。绑定存在本机，退出世界后移除动作。参考 bay、salt-coast 的动作和双语标签。

### 创造物品栏分类（受信根包实验接口）

根包可提供 `ui/creative.json` 对象，其中 `tabs` 数组声明 1 到 10 个分类。可选的 `icons` 对象用 `all`、`search` 和 `personal` 指定导航图标的物品 ID。每个分类形如
`{"label":"tab_stone","icon":"coast:item:salt_brick","items":["coast:item:salt_brick"]}`。
`label` 引用包内本地化键，图标与条目使用完整物品 ID。每组最多 1024 项。仅显示当前宿主允许放置的物品，空组隐藏。全部和搜索页包含附加包条目。声明不会授予任何物品或操作权限。
格式错误或缺少标签时拒绝挂载，附加包不能替换分类。不声明时保留紧凑目录。

### 山系、水系与林下植被

在 `Terrain` 维度声明 `"wild": true`，启用分叉山脊、断崖、内海、裂谷及地下水道。默认关闭，其他算法设为 true 时拒绝加载。该开关写入生成器配方。根包的 `layers.caves` 控制可玩窗口是否实体化洞穴和地下水，水使用该包的 `liquid`。地下水是生成时的水体，不模拟流域水量。

启用 `wild` 的地形根据种子和自然地形计算长期风场、雨影、林线和雪线。根包的 `climate.rain` 为每个天气周期的基础降雨概率，0 和 100 始终保持原值。中间值随当地水汽和降水调整，作物及火源各按自身位置判断。玩家编辑保存在区块记录中，不会触发气候或群系重算。生成器配方会记录环流、河谷和区域地形版本，缺失或不匹配的旧版野外世界无法直接重载。非 `wild` 维度保持原有气候规则。

在 `wild` 陆地上，群系 `temperature` 与当地气温共用同一高度修正，单位为 0.1°C。寒冷低地也能命中 `Land`，而 `Alpine` 只表示在林线与常年雪线之间，不保证低于冰点。需要冰雪时可用 `"temperature": [-1000, 0]` 限定低温候选，并提供较低优先级的无雪地表。

群系 `paint` 可选 `"understory": [["mygame:block:fern", 4], ["mygame:block:bloom", 9]]`，最多 8 项，分母为 1–65535 的整数。仅在干燥且未替换为陡坡材质的地面上，按世界坐标形成斑块，按声明顺序尝试，首个命中占用一格。`plant` 有优先权。未注册、未声明依赖的引用和无效分母拒绝加载。

`landmarks[].cluster.density` 是可选的整数百分比，范围 0–100，缺省为 100。它将每个候选通过局部密度筛选的概率乘以对应比例。0 关闭该组，不阻止后续规则匹配。非整数和越界值会使会话创建失败。用 `cargo test -p craftverse-session independent_groves` 验证独立根包的稀疏和禁用行为。

根包的 `landmarks[].cluster` 可选 `biomes`，为至多 64 个已注册群系 ID 的列表。空列表不限制群系，非空时树根位置还须命中其中一个群系。树干、树冠仍由包内的 `parts` 和 `variants` 定义。未知群系拒绝创建会话。

`Terrain` 可声明 `highlands: { "start": 400, "percent": 145, "ceiling": 2576 }`。只缩放起点以上的地表高差，百分比允许 100–300，上限须在维度内且高于起点。未声明时保持原尺度。根包 `climate.cloud_y` 为云层的世界 Y 坐标，缺省不显示云层。

`Terrain` 还可声明 `veins` 矿脉数组（最多 32 项），可选 `deep: [Y, 方块ID]` 指定深层基岩。每项使用唯一的整数 `salt`、矿石 `block`、可选深层变体 `deep_block`、半径 `radius`（1–3 格）和 `profile`（2–12 个按高度递增的 [Y, 千分率] 节点）。节点之间线性插值，每个 8 格见方的候选体积至多一簇，区间外不生成。可选 `min_surface` 限定地表海拔下限，`buried` 为贴邻洞穴空气时剔除的百分比（0–100）。多个矿脉命中时按声明顺序取第一项。非法参数、越界高度、缺失方块或依赖拒绝加载。启用 `layers.caves` 的起始地形按相同坐标生成矿石和深层岩石，洞室和水道优先，玩家编辑最后覆盖。

`Cavern` 可在维度中声明最多 8 条 `veins`。例如独立包在自己的岩体中生成盐矿时可使用

```json
{
  "salt": 812,
  "block": "shoal:block:salt_brick",
  "hosts": ["CavernRock"],
  "size": 7,
  "profile": [[-96, 300], [180, 120]],
  "double_in": "Columns",
  "buried": 100
}
```

高度、千分率、种子盐、优先级和方块依赖检查沿用上面的规则。每个 8×8×8 空间单元内沿相邻面生长一簇，`size` 限制候选方块数（1–16）。`hosts` 至少选一种原生岩层材料，可选 CavernRock、Ash、Basalt、Blackstone，不可重复。可选 `double_in` 取群系的 `cavern.form`，匹配处的概率翻倍，最高 1000‰。`buried` 检查六个方向的天然空气，跨区块有效。矿物先于玩家编辑，检查时忽略植被和已挖掘的孔洞。洞穴配方拒绝 `radius`、`deep_block` 与 `min_surface`，其他算法拒绝洞穴专用参数。原生 `CavernColumn.spans()` 仍表示岩体和流体。点查询返回 `Material::Ore` 和 `Sample.mineral` 中的实际方块 ID。运行 `cargo test --release -p craftverse-session standalone_cavern_veins` 可验证独立根包的实际矿层以及非法配置被拒绝。

### 海床和水下群落

起始 `Terrain` 维度的 `Seafloor` 群系支持 `paint.marine` 数组。最多声明 12 个斑块规则。按声明顺序取第一个同时满足水深、海表温度和斑块阈值的规则。未命中时使用原来的 `paint.top`。河湖、地下河和海面覆盖层不参与。

```json
{
  "top": "example:block:gravel",
  "marine": [
    {
      "salt": 7,
      "depth": [4, 35],
      "temperature": [40, 190],
      "scale": 16,
      "threshold": 34,
      "bed": "example:block:sand",
      "growth": {
        "density": 30,
        "height": [2, 8],
        "species": [["example:block:stem", "example:block:tip"]]
      }
    }
  ]
}
```

同一群系各项的 `salt` 是互不重复的 32 位无符号整数。`depth` 的单位为格，取 1–65535。`temperature` 是以 0.1°C 为单位的有符号整数。范围包含两端，最小值不得大于最大值。`scale` 为 1–512 格，`threshold` 为 0–100 的整数，值越大，保留的斑块越小。每个斑块使用 `bed` 指定基底。省略 `growth` 只替换海床。提供时，`density` 为 0–100 的整数百分比，`height` 为 1–32 格的区间，`species` 包含 1–8 对 [主体 ID, 顶端 ID]。按世界坐标在斑块内分簇选择物种，每列最后一格用顶端，其下使用主体。生成高度最多为水深减一，水深不足时不生长。水下生成的交叉面植被保留浸水判定。

方块 ID 须已注册且来自本包或直接依赖。非法引用、非海床群系、参数越界和无效区间会拒绝会话创建。可用 `cargo test -p craftverse-session marine` 复验。

### 地表岩层

起始 Terrain 维度的干地群系可以在 `paint.strata` 声明按绝对高度分布的岩层，例如 `[["mygame:block:shale", 8], ["mygame:block:chalk", 2]]`。从 Y=0 开始向上循环，负高度沿用同一周期。平地保留 `top`，达到 `steep` 阈值的坡面露出对应高度的层，表土下 24 格内的填充也沿用这套岩层。实际加载深度受根包地表层设置限制。矿体、空腔、洞底覆盖物和已保存的玩家修改优先。水下不适用。

省略或空数组表示沿用默认地层。最多 16 段，每段厚度为 1–65535 的整数。越界、缺少定义或未声明依赖的方块引用在打开包时拒绝。
