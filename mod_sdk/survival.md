# 生存数据草案 1

受信目录沿用 [根包契约](game.md) 和 [工坊](workshop.md)。以下都是 data/workshop.json 格式 1 的可选数组。新定义归本包，引用仅限本包和直接依赖。宿主加载时整批校验，拒绝重复、越权、失效引用、未知字段和越界数值。独立校验器只检查清单与方块。用 pnpm test:packages 运行宿主校验及交互回放。

## 采集

以下数组放在 gathering 对象内。工具类别的 ID 类型为 `tool_kind`，掉落表使用 `loot_table`。采集目标使用 `block`，工具和掉落物使用 `item`。

- toolKinds 声明稳定 ID，tools 每项给本包耐久物品 item 指定 kind 和 level（1–255）。其他包可以制作同类工具。可选 speed（1–255）指定匹配类别的挖掘倍率，缺省为等级加一。可选布尔值 wearOnMismatch 让工具在成功破坏其他类别的方块时也磨损。可选布尔值 silkTouch 让符合采收资格的工具选用方块声明的精准采集表。两项缺省均为 false。这是物品定义上的固定能力，玩家还不能给任意物品附魔。
- tables 每项含 id 和 1–16 条 drops。每条提供合法 stack，可选 min 为 1 到 stack.count，宿主按坐标确定闭区间内的数量。每条都结算。固定产量省略 min。
- harvest 每项指定本包 block、基础耗时 ticks（1–65535）和 table。可选 kind 指定工具类别。level 缺省 0 允许徒手采收，正值要求匹配且等级足够。无规则或资格不符时默认拒绝破坏。正等级规则可加 unqualifiedTicks（1–65535），允许未达标者按此基础耗时破坏，但不结算掉落和成长。成功破坏时匹配工具消耗 wear 点耐久（缺省 1），启用 wearOnMismatch 的非匹配工具同样磨损。采收规则可显式写 `"wear": 0` 免除两种磨损，例如徒手一击可拆的火把。正值为 1–65535，须同时指定 kind，否则拒绝加载。
- 耗时先按采收资格选取基础耗时，再除以匹配工具的倍率并向上取整，最后乘以 tickSteps（每刻的模拟步数，1–255，缺省 1）。不匹配时倍率为 1。任一基础耗时乘以 tickSteps 超过 65535 时拒绝加载。
- 可选 natural 表只在未编辑的原生方块上生效。可选 silkTable 优先于其余各表，要求声明 kind，且必须同时满足匹配类别、等级达标和工具有 silkTouch。所有表都须已注册并可见。未声明 silkTable 时沿用原表。宿主从当前持有物和世界确定分支，玩家请求不能指定资格或掉落表。
- harvest 可选一个 `stateTable`，例如 `{"when":{"type":"double"},"table":"shoal:loot_table:pair"}`。宿主在采收资格通过后，依次选首个适用的 silkTable、natural、stateTable、chanceTable、默认 table，只结算一次。when 中所有键值都要与破坏前的方块状态相符，未指定的属性不限。空条件、重复属性、没有任何已注册状态满足的组合和不可见的表都会导致包加载失败。该分支不改变耗时、资格或工具磨损。
- harvest 可选一个 `chanceTable`，例如 `{"percent":10,"table":"shoal:loot_table:salt_brick"}`。percent 必须为 1–99 的整数，表必须已注册且可见。仅在没有命中更高优先级的表时，宿主根据世界种子、坐标与区块修订号抽取 0–99 的整数。小于 percent 时用该表替代默认表，否则用默认表。重复提交同一修订不会重抽，重新放置后有新机会。落地方块转为物品不触发采收。
- harvest 可选布尔值 `worldDrop`。缺省为 false，产物直接存入背包，空间不足时拒绝整笔交易。true 时只结算掉落表和工具磨损，跳过直接入包的成长奖励。产物在被挖单元生成，归当前世界和维度。单维度最多 256 堆，容纳不了整批时返回 `full`，保留方块和工具。无需声明 climate。
- 世界掉落物随模拟记录保存。加载状态下经过 30 个模拟步后，具有物品权限的存活玩家靠近就能拾取，按堆叠上限填入背包，余量留在原处。满包不阻止挖掘。未加载时暂停，累计 18000 步后消失。玩家主动丢弃的个人物品仍沿用背包内的附近拾取操作。
- 创造仍用物品 ID 即时编辑。生存 request_edit 传背包前九格的零基十进制格号。宿主把持有栈和格号绑定到一次请求。每步至多推进一次，返回 working 或 ok。换目标、换格、停挖、暂停或背包交易中断进度。放置只消耗实际持有的可放置物品，碰撞失败不扣料。数据包不能调用宿主命令。

例如下列规则配合 speed 为 2 的合格工具，破坏需要 69 步，空手需要 450 步且没有掉落。示例假设类别和两张表已在同一包注册。

```json
{
  "block": "shore:block:rock",
  "kind": "shore:tool_kind:chisel",
  "level": 1,
  "ticks": 45,
  "unqualifiedTicks": 150,
  "tickSteps": 3,
  "table": "shore:loot_table:chips",
  "silkTable": "shore:loot_table:rock",
  "worldDrop": true
}
```

在已有采集规则中添加 `"worldDrop": true` 即可改用世界掉落。运行 `cargo test --locked -p craftverse-session --lib wood_pack_tests` 对照主仓库 `game/engine/session/src/wood_pack_tests.rs` 中的两种纯数据样例。测试在内存中给 bay 附加包的原砖和 shoal 独立根包的盐壳设置徒手采收，分别验证多堆产物和无气候模拟。采后 10 步保存，重开后第 20 步拾取，再按包内配方制砖、放置并重开。

运行 `cargo test --locked -p craftverse-session --lib interaction::stone_tests` 验证主仓库的采石用例。bay 在内存中声明一把可合成的精准采集工具，采集天然和放回的石头并重开存档。独立根包 shoal 的变体验证同倍率工具在等级不足时只破坏盐壳，达标后才获得精准采集产物。两种组合都通过受信包加载入口执行。这个接口尚未向玩家安装的外部数据包开放。

独立根包 shoal（主仓库 `tests/fixtures/packs/shoal/data/workshop.json`） 原例复制自 salt-coast，种子 42 选生存。空格无法开采盐壳，等级 2 的潮凿连续 4 步采得 3 份盐晶，耐久从 8 降至 7，放入同一合成格得到砖和包纸。脚本 scripts/session.mjs 对照原生和 WASM，并故意删除掉落引用验证拒绝。

运行 `cargo test --locked -p craftverse-session --lib slab` 验证[按状态掉落的包样例](../game/engine/session/src/materials/slab_tests.rs)。附加包 bay 的双层砖掉 2 件，独立根包 shoal 的双层盐砖掉 3 件。测试通过受信配置加载，分别放置、合并、保存、重开后采收。缺依赖、无效条件和失效表会被拒绝。

## 工具原位加工

在 `gathering.transforms` 数组中声明规则。例如在受信包中为盐壳增加凿刻操作。

```json
[
  { "block": "shore:block:crust", "kind": "shore:tool_kind:chisel", "result": "shore:block:cut_crust", "wear": 1 }
]
```

同一来源方块与工具类别的组合最多一条规则。来源和结果是本包两个不同的方块，工具类别可引用直接依赖，任何已注册的同类耐久工具均可使用。`wear` 为必填的 1–65535 整数。禁止转换设备、电路、作物植株、传送入口或世界液体。无效声明拒绝加载。

- 默认在实心立方体间保留全部属性，结果须支持来源的每组属性。
- `resetState: true` 使用结果方块的初态。可用于实心立方体和从底面铺满整格的单个长方体 elements，排除下落方块。结果高度不能超过来源。降低表面时，门、依附物或上方作物会阻止转换。
- `clearAbove: true` 要求上方已加载且为空，并排除从底面使用工具。省略该项允许从任意面加工。
- `drop` 可声明一组有效的物品栈，例如 `{"item":"shore:item:salt","count":1}`。成功后在命中面外生成一次世界掉落，不再执行采收掉落。掉落位置不可用或该维度掉落队列已满时不改块、不扣耐久。

生存玩家使用工具时，宿主复核射线、手持格和使用、破坏及放置权限。成功后原地替换方块并扣耐久，耐久耗尽移除工具。错用工具不会执行加工。多人使用带目标的交互请求，通用命令不能代替。当前创造目录仅提供可放置物品，可直接放置结果方块。

运行 `cargo test --locked -p craftverse-session --lib interaction::stone_tests` 验证受信样例。bay 附加包用依赖包的斧类加工自有横梁，重开保持横向。同一横梁也能用依赖包的锄加工，要求上方留空，转换后恢复竖向并掉落木棍。独立根包 shoal 用潮凿加工天然盐壳，扣三点耐久后重开，并测试可选盐晶掉落。用例还覆盖缺依赖、重复规则、零磨损、非法结果和状态不匹配。

## 上方覆盖后的地表转换

受信包可在 `gathering.covered` 中声明低矮地表被完整实心方块覆盖时的变化。示例使用包内已定义的方块。

```json
[{ "block": "shore:block:track", "result": "shore:block:soil" }]
```

- 每个来源只允许一条规则。来源为从底面铺满整格、高度不足一格的单个实心长方体 `elements`，结果为本包的完整实心立方体，使用初态。两者均归本包所有，不能是下落方块、设备、电路、传送入口、液体或作物植株。非法定义在启用前拒绝。
- 玩家在正上方放置完整碰撞立方体或拼成双层台阶时，下方地表和上方方块一起提交。落下的完整方块也可触发。单层台阶、水和无碰撞装饰不触发。直接把这种地表放在完整覆盖物下时也使用结果初态。移走覆盖物后保持转换结果。
- 转换不额外消耗物品或产生掉落。宿主校验命中与原方块，若抬高地表会与角色重叠则拒绝放置，失败不改写地表。规则响应交互和落地，不扫描未编辑的生成地形。

运行 `cargo test --locked -p craftverse-session --lib -- materials::cover_tests`。附加包 bay 和独立根包 shoal 分别用自己的砖覆盖低矮地表，重开后核对两格及背包。重复规则及跨包改写会被拒绝。官方包用例验证铲土、被角色挡住的放置、台阶拼合和落沙覆盖。

## 随上方覆盖物切换状态

受信包可在 `gathering.coverStates` 里让本包的完整地表根据正上方一格切换外观。例如下面的地表需要预先定义 `frosted=false` 和 `frosted=true` 两种状态。

```json
{
  "block": "shore:block:soil",
  "property": "frosted",
  "covers": ["shore:block:frost", "shore:block:ice"],
  "color": [218, 230, 246]
}
```

- 同一地表只能声明一次。它须为无下落行为的实心立方体，只有该属性的两个字符串值，初态为 `"false"`，两态亮度相同。设备、作物、液体及电路等受保护方块不可作为地表。`color` 是覆盖态的无贴图 RGB 颜色。
- `covers` 列出本包或已声明依赖的方块 ID，不能为空或重复。任一状态均匹配。未注册的覆盖物、跨包改写或不满足上述条件时整包拒绝加载。
- 放置地表或增删覆盖物时，宿主依同一事务的最终布局决定状态。加载区块时根据实际覆盖重新计算。遮住后为 `"true"`，移走后恢复 `"false"`。转换不消耗地表物品，也不额外结算采收。多层积雪、融化和扩散需另行声明玩法。
- 用 `cargo test --locked -p craftverse-session --lib -- materials::cover_tests::cover_states` 复验附加包与独立根包的放置、挖除、重开及无效规则。

## 手持物品与方块交换

在受信包的 `gathering.exchanges` 中为一件手持物品和一个目标方块声明一条生存模式规则。以下两条示例假定物品和方块已注册。

```json
[
  { "item": "shoal:item:vial", "block": "shoal:block:brine", "output": "shoal:item:sample" },
  {
    "item": "shoal:item:sample",
    "block": "shoal:block:crust",
    "result": "shoal:block:patina",
    "output": "shoal:item:vial"
  }
]
```

- item 属于本包。output 可来自本包或直接依赖。两者必须不同且都没有耐久，固定消耗一件、返回一件。相同的物品与目标组合不可重复。
- 设置 `"collect": true` 时，省略 result。空容器 item 不可放置，满容器 output 的上限必须是 1，且 places 指向 block。三者须属于同一包。目标仅支持无下落、非设备的单状态立方体。每种满容器只能绑定一个空容器。比如 `{"item":"bay:item:pot","block":"bay:block:resin","output":"bay:item:resin_pot","collect":true}`。生存使用时宿主先检查使用权、破坏权、背包空间和支撑关系，取走整格并装满一件。主液体不足满格时拒绝。倒出沿用放置入口，要求使用权和放置权，成功才原槽返还空容器。创造放置不消耗或返还容器。
- 取样和收集共用一条射线，到最先遇到的主液体、可收集方块或通常可选取的方块为止。没有匹配规则时不会隔着它取样。
- 未设置 collect 且省略 result 时，block 必须为根玩法声明的可见液体 layers.liquid，使用空碰撞的立方体。宿主按原交互距离取准星首先命中的液体，实体方块会挡住射线。液体保留，其他物品的瞄准和挖掘不受影响。
- 指定 result 时，block 与 result 都属于本包，必须不同。目标为完整实心立方体，结果为单状态实心立方体或单个从底面铺满整格的长方体 elements。排除下落方块、设备、电路、作物、液体与传送入口。目标换为结果初态，无采收掉落。存在依附物、门或上方作物时拒绝转换。
- 宿主校验背包槽、准星、物品使用权及本步操作次数，改块还要求破坏和放置权。消耗最后一件时在手中返回产物，余下多件时先合并到背包已有堆，再使用空槽。背包已满且无法放入、无权限或场景不再允许时不扣物、不改块。无效定义在启用前拒绝。联机使用带目标的面板打开请求，宿主重新校验所选槽的目标。

运行 `cargo test --locked -p craftverse-session --lib -- containers_exchange bottles_water guest_must_use_the_bottle`。附加包 bay 使用依赖包的水，独立包 shoal 使用自己的盐水。两者都验证装瓶、改块和重开，并覆盖规则冲突、非法结果、背包已满和拒绝放置。官方用例还验证生存制作和访客重复请求。

## 可下陷的低温方块

受信包可以在 `gathering.reactions` 声明 `{"block":"bay:block:drift","freeze":{"delay":420,"interval":120,"damage":1,"dragMilli":3500}}`。仅允许本包的单状态、无碰撞、无下落行为、非液体立方体。允许用方块定义的 movePercent 控制移速。dragMilli 为 1–10000，按千分之一传入统一阻力模型，不启用游泳或浮力。delay 为 1–3600 步，interval 为 1–600 步，damage 为 1–20 点。越界参数、设备、机关、主液体和接触液体均拒绝启用。

生存玩家和生物陷入后累积暴露时间，达到 delay 后受伤，此后每 interval 步再受伤。脱离后每步恢复两步暴露量，存档重开保留进度。装备可设置 `"insulated":true` 阻止冻结，只有穿在脚上的保温装备才允许从上方踩住表面，潜行可主动下陷。仅持有装备无效。此类方块可被瞄准，收集仍须显式配置容器规则。

根包的 fauna 条目可用 `extraDrop` 增加一份随击杀结算的物品栈，引用和数量按 drop 校验。地面空间不够时不移除生物或发放部分产物。

运行 `cargo test --locked -p craftverse-session --lib -- powder_snow buckets_take`，验证官方取放、制作、装备、主动下陷、存档和生物掉落。bay 附加包和 shoal 独立包分别声明自己的低温方块与脚部装备，验证非法参数、重开和卸下装备后的冻结。

## 踏水结冰与分级融化

受信包可在脚部装备上声明 `"frostWalk":{"block":"bay:block:rime","radius":3}`。半径限 1–4 格，方块须属于本包或已声明依赖的包，并同时配置下节的 `cracking` 和 `"thaw":true,"melt":12`。无效引用、半径或装备槽会拒绝加载。该能力独立于 `insulated`。有放置权限的角色穿戴后在地面行走或落地时，脚下同一高度、圆形范围内上方为空的满格主液体才会结冰，跳过被实体占据的格子。

组合规则改用光照计时，踩踏不会加速。默认每过 interval 步检查一次。仅分级融化允许在 cracking 里另设 minInterval，范围为 1 至 interval。每次以世界种子、坐标和模拟步在闭区间内确定下次间隔。天空光按昼夜和天气折算，与局部光取大值。亮度达到 melt 减当前 age 时推进一级，六面同类邻居达到四个时每次只有三分之一机会推进。age 为 3 时再推进会还原主液体，在 evaporates 指定世界中直接消失，同时相邻同类各推进一次，最多传播一层。每个实例保留至多 512 个计时位置，未加载区块暂停计时，满时暂停生成新冰。仅需临时方块时可用 silkOnly 且省略 silkTable，匹配的精准采集工具破坏后不掉物品也不留水。

## 踩踏开裂与侧面凝固

受信包在 `gathering.reactions` 中声明 `{"block":"bay:block:shell","cracking":{"interval":72,"colors":[[140,180,215],[112,151,203],[93,121,168]]}}`。仅接受本包无下落行为的完整实心立方体，必须只含 age 为字符串 0、1、2、3 的四个状态，初态为 0。colors 为三个裂纹阶段的无贴图颜色。interval 为 1–600 个 60 Hz 模拟步。此规则要求根包启用气候时钟。

玩家或生物踩上后立即推进一级，持续站立时按间隔推进。离开后保留裂纹，冷却按世界实例计时，多人同格不会加速。最后一级再受压时移除方块，周围六面同类方块各推进一级，连锁只传播一层。冷却和裂纹保存在各自世界中。每个实例最多 512 个冷却位，满时推迟新踩踏。

另一种本包实心整块可以声明 `"sideFreeze":"bay:block:shell"`，目标必须声明踩踏开裂。放置或流动引发接触时，仅水平四邻的主液体会凝固，保留触发块，跳过角色或生物占据的位置。不依赖液体名称或特定运行时编号。拒绝缺失引用、外包目标、无效状态和受保护设备。

## 冰面与融化

受信包可在 `gathering.reactions` 设置 `{"block":"bay:block:frost","traction":80,"melt":12,"thaw":true,"evaporates":["bay:world:desert"]}`。traction 是玩家站在整块实心立方体上时每个模拟步向目标水平速度靠近的千分比，取值 1–1000，默认 1000。跳跃、空中控制和介质阻力仍由宿主管理。

thaw 仅用于单状态、无下落行为的实心立方体，必须设置 1–15 的局部融化光照阈值 melt。达到阈值时变为主液体。在生存模式中配合 `silkOnly`、`silkTable` 和 `worldDrop`，普通破坏时仅在下方有完整实心支撑或液体时留下主液体，精准采集走掉落表。evaporates 只能列出本包或直接依赖的世界 ID，这些世界融化后只清空方块。液体活动格或依附物掉落空间不足时推迟融化，拒绝本次需产液的破坏。引用受保护的设备、作物或机关，以及不合规的形态、参数均拒绝启用。

运行 `cargo test --locked -p craftverse-session --lib -- materials::ice_tests ice_compression addon_silk_tools`。bay 的精准采集工具可回收三种冰。bay 和 shoal 的融化方块分别产生主玩法的水和独立玩法的盐水，重开后验证产物。

## 吸水方块

受信包可在 `gathering.absorbents` 放入形如 `{"dry":"bay:block:cloth","wet":"bay:block:soaked","radius":3,"capacity":8,"dryIn":["bay:world:kiln"]}` 的规则。干湿方块须为本包两个不同的单状态实心立方体，不可重复参与其他吸水配对。拒绝下落方块、设备、机关、传送入口、作物和主液体。radius 为 1–7 步，capacity 为 1–64 格。可选 dryIn 为本包或直接依赖的世界实例 ID 列表，匹配时放置湿块会变干，未启用的世界不触发。

主液体必须无碰撞且不下落。放置干块或相邻出现主液体时，宿主从六面按广度优先搜索已加载的连通液体，每格计一次，流动的薄层同样计一格。不能穿过空气、固体或其他液体。成功移除至少一格时才变湿，变湿和移除液体使用同一世界事务，清除对应流动记录。依赖宿主的地形、流动与放置权限，无法操作未加载区域。

运行 `cargo test --locked -p craftverse-session --lib -- sponge absorbent_packs`。附加包 bay 和独立包 shoal 使用本包的干湿方块，验证容量、错误定义和保存重开。官方用例还覆盖跨区吸水、流动、下界放置和熔炉烘干。

## 生命与环境

在 workshop 的 attributes 数组声明 {id,max,initial}，上限和初值为 1–65535，初值不超过上限，最低为 0。属性使用 `attribute` 类型，持续效果使用 `effect` 类型。starts 的可选 life 选择 health，可选 stamina、hunger、air，各绑定不同的属性 ID。创造模式和省略 life 的角色不运行结算。

- stamina 选择 {id,interval}。每 interval 步持续移动消耗一点，静止恢复一点，耗尽减速。
- hunger 和 air 选择 {id,interval,damage,period}。分别按全程、眼睛浸入根包液体的连续步数消耗。离水立即回满氧气。耗尽后每 period 步扣 damage 点生命。
- fall 可选 {safe,damage}。落地时每超过 safe 格一整格扣 damage 点生命。进入液体清除累计落距。safe 是非负整数，interval、period 和 damage 是 1–65535 的整数，60 步为一秒。
- foods 每项指定本包 item 和 restore（属性 ID 到正整数）。选中背包格后请求 eat，属性未启用或全满时不扣食物。存档按角色保存各属性、连续计数和落距，暂停或离线不推进。

## 装备与效果

- equipment 数组指定本包不可堆叠的 item、attribute 和可选的 bonus（正整数）。省略 bonus 时装备只参与战斗防护，不改变属性上限。可选的 slot 为 head、chest、legs 或 feet，省略时使用 chest。每个部位只能放一件对应的装备。equip 传背包格号，与对应部位交换。unequip 卸下首件装备，需要空格。非装备物品和错误部位会被拒绝。生存角色还有独立的副手格，可放置一个合法物品栈。副手和装备都随角色保存，并遵循 keepItems。无对应属性时拒绝。
- effects 数组的每条定义含 id、attribute、bonus、ticks（1–65535）、layers（1–16）。foods 可以附带 effect，此时 restore 允许空表。再次进食增加一层并刷新整组倒计时，满层只刷新，完全相同时不消耗。dispel 传完整效果 ID 移除整组。包不能伪造持续时间或叠层。
- 加成只影响属性上限。每次从基础值、装备和各层计算，按 65535 截顶，卸下、到期或驱散时当前值同步限幅。单角色最多 16 种效果。保存装备原栈、效果 ID、层数和剩余步数。载入核验来源和上限，拒绝失效的状态。

附加包 mist（主仓库 `tests/fixtures/packs/mist/data/workshop.json`） 用 `craftverse:tag:earth` 标签中的物品制作雾盐片，进食获得浮沫。mistReverse 反转目录顺序，回放比对两次叠加、驱散、重复驱散和仅剩一步时的状态。shoal 可穿戴潮凿增加氧气上限，食用盐晶获得潜潮。包内 effect_ 加效果短名提供显示名称。

## 重生和成长

life 可声明 respawn，含 offset（相对于原出生点的水平两轴偏移，各 -4 至 4）、keepItems 和 keepXp。缺省为原点且保留两者。生命归零暂停角色操作，只接受无参数 respawn。由宿主先检查原地面，再查相邻位置（半径 4、上下 4 格），要求完整支撑、无液体、全身无遮挡。全部失败时保持死亡与原存档。成功时恢复初始属性，清除效果。keepItems 为 false 时背包和装备掉在死亡位置，掉落列表容纳不下的栈保留。工坊和个人箱不变。

`starts[].life.growth` 由根包选择。省略时角色不累计经验。启用时经验上限为 65535，重生时由 `keepXp` 决定是否保留。

- `"growth": "experience"` 只累计显式结算的经验。例如玩家取走燃料工站产物或拆除设备时，宿主按[加工配方的经验规则](workshop.md)结算。普通采集不增加经验，达到任意经验值都不会发物品。官方基础玩法使用这个选项。
- `"growth": {"threshold": 2, "reward": {"item": "shoal:item:wrap", "count": 1}}` 是独立根包 shoal 使用的奖励规则。除显式结算外，成功采集从未编辑过的方块且掉落直接入包时另得 1 点经验。地面掉落和挖回放置物不给这 1 点。首次达到 `threshold`（1–65535）时，在同一交易发放 `reward` 指定的合法物品栈。若奖励放不下，整次操作失败，未结算的经验仍留在设备中。死亡重置经验时保留已领奖标志，重放和重载均不重复发奖。

未知模式、无效门槛或非法奖励栈会导致加载失败。仅累计经验的角色不能载入已领奖的状态。

## 生存初始物品

starts 可选 survivalItems，与 items 共用容量和物品栈校验，仅生存新角色使用，空数组代表空手。省略时沿用 items。

## 材料规则

受信包可在本包的 `gathering.harvest` 中给方块设置 `experience: [min,max]`（自然生成、合格且未精准采集时），或 `silkOnly: true`（只允许精准表掉落，无精准表时无掉落）。`scaledDrops: "layers"` 让一份产物按层数结算。具有 `layers` 属性的 elements 模型需要声明 1–8 八种状态，初始为 1，每层高 2/16，同一物品顶面续放一层。

受信包可用 `gathering.reactions` 数组声明材料变化。每条使用本包 `block`，可选同形态 `next`（随时间转化）、`waxed`（同时指定消耗的 `wax` 物品）、`scraped`（同时指定 `scraper` 工具类别）。变化保留原状态，拒绝未注册、跨包写入、重复源、形状不兼容和受保护设备。定时规则在启用气候的世界中按玩家附近的有限位置抽样。双格及容器需单独的联动能力。

定时变化的 `spread` 指定可替换的土壤，`fade` 指定遮光退化结果，`fertilizer` 指定消耗品并关闭自然扩散。`buds` 是从空气开始的无碰撞芽体序列，`hanging` 要求上方有液体并只朝下生长。`dry` 结合下隔一格的 `catalyst` 指定脱水结果。`melt` 是融化所需的最低局部光照。`glow` 使用方块的 lit 两态，`gas` 表示覆盖液体中的呼吸限制。铜门类变化会一次更新上下两格。

采收表的 `fortune: true` 允许合格工具以 `fortune: 1` 至 `3` 请求额外产量。宿主按位置确定倍率，最高为等级加一。工具不能同时声明精准采集和时运。启用时表内每种产物的最大数量不得超过堆叠上限的四分之一，且不能同时声明分层、自然、状态或概率分支。精准表优先。官方生存模式尚无附魔入口。

无碰撞的 cross 方块可声明 `tip`，值为失支到下落的延迟步数（1–255）。上下都失支时沿用普通下落实体，落地变为物品。每条 `drips` 用三个 ID 指定上隔一块实心方块的液体、下方十格内无遮挡的容器方块和注满后的同形方块。容器须为无库存的普通方块。`gas` 规则可配 `vents`，按顺序指定使上方气柱间歇或持续造成伤害的两种下垫方块。独立包可参考会话测试 `material_wax_requires_compatible_owned_targets_and_survives_reload`，同一用例覆盖附加包与独立根包的物品消耗、无效目标拒绝和存档重开。
