# 工坊数据草案 1

纯数据 Mod 可在清单旁提供 `data/workshop.json`。见独立海岸工坊（主仓库 `tests/fixtures/packs/salt-brick/data/workshop.json`）和依赖官方包的配方（主仓库 `tests/fixtures/packs/coast-addon/data/workshop.json`）。目前通过宿主选择包和初始配置，玩家安装入口尚未开放。只通过方块静态检查不能证明工坊可用。

文件包含 `format: 1` 和下列可省略的数组。定义和引用都使用 `<package>:<type>:<name>`，同包内同类名称不得重复。定义归本包所有。引用只可指向本包或清单直接依赖的内容。先按依赖顺序登记，再冻结整个世界。缺失类型、类型不匹配、失效引用或歧义导致整批失败，旧世界保持不变。

数组 `items`、`tags`、`recipes`、`stations`、`processes`、`starts` 的 ID 类型依次为 `item`、`tag`、`recipe`、`station`、`process`、`start`。例如背包里的 `coast:item:salt_brick` 通过 `places.id` 引用 `coast:block:salt_brick`。这两个 ID 不能互换。物品和它所放置的方块可以使用不同的名称。

| 数组 | 行中除 id 外的字段 |
| --- | --- |
| items | `limit` 为 1–65535 的整数。可选最大耐久 `durability`，指定后只能单件携带。可选 `places` 含方块 `id` 与完整 `properties`，须能解析为已声明的状态。 |
| tags | `items` 是非空、不重复的物品 ID 列表，不嵌套标签。 |
| recipes | `pattern` 只有一项。用 `fixed` 按行给出 4 或 9 格，空位写 null。用 `any` 给出 1–9 格无序材料。可选 `workbench` 限定合成台。每格声明 `item` 或 `tag` 及正整数 `count`。产物 `output`、可选余料 `remainder` 都是完整物品栈。 |
| stations | `slots` 按顺序声明 1–4 个消耗槽的容量，`output` 是单个只读产出槽的容量。容量范围同物品上限，实用上限取两者较小值。可用 `fuels` 声明[燃料工站](#燃料工站)。 |
| blockUses | 按本包方块 ID 绑定合成、储物或加工用途。详见[使用方块](#使用方块)。 |
| processes | `station` 引用设备类型，`inputs` 按槽位顺序逐一给出材料，语法与合成格一致。`ticks` 为 1–65535 的固定步数，`output` 是完整物品栈。燃料工站只声明原料，可另设 `experienceHundredths`。 |
| starts | `items` 按背包顺序提供初始物品栈，`capacity` 为 1–256，`station` 指定设备类型。可选布尔值 `portableStorage` 缺省为 true，兼容已锁定的个人储物和设备。设为 false 时，设备只用于世界内装置，随身界面仅提供背包和合成格。访问未开放的槽位、领取成品或载入含非空个人容器的记录会被拒绝。快捷移动在前九格与其余背包格间转移。宿主选择一个配置，仅在新建时发放。其他配置不自动叠加。 |

栈含 `item`、正整数 `count` 和仅限耐久物品的剩余 `durability`（1 至最大耐久）。材料数量按最低要求匹配，多出的部分留在原槽。一次合成的产物与余料必须同时放得下。固定与无序、具体物品与标签相交也算歧义，不靠文件顺序选择。未声明 `fuels` 时，加工设备的每个槽须符合至少一条共同的配方。进度属于实例，切换加工配方或缺料清零，输出放不下时暂停，完成时原子扣料。世界存档须结合原包锁和设备类型恢复。设备类型本身不会创建方块、面板或授予操作权限。

### 合成范围

随身合成区是 2 × 2，声明 `kind: "crafting"` 的方块提供 3 × 3。配方不指定 `workbench` 时，四格有序和最多四格无序配方在两种合成区通用。九格有序和五至九格无序配方只上工作台。即使有留白，九格声明仍要求工作台。指定 `workbench` 后，即使只需一格也限该方块。本包或直接依赖须已为该方块声明合成用途。它与加工用的 `station` 是不同的引用。

例如，下列配方只在本包的 `bench` 上可用，前提是已声明对应物品和方块。

```json
{
  "id": "shore:recipe:frame",
  "workbench": "shore:block:bench",
  "pattern": {
    "fixed": [
      { "item": "shore:item:strip", "count": 1 }, null, null,
      { "item": "shore:item:strip", "count": 1 }, null, null,
      { "item": "shore:item:strip", "count": 1 }, null, null
    ]
  },
  "output": { "item": "shore:item:frame", "count": 1 }
}
```

有序配方允许在合成区内平移和左右镜像，行列间的空位必须保留，不能旋转或上下翻转。无序配方的每项各占一格，单格堆叠不能充当多格。每格可用任一满足数量的具体物品，多格可混用标签成员。自动填料可合并同一物品的分散库存。不同物品不能混在同一格。

同一合成区可同时匹配的两条配方会使包加载失败，包括平移、镜像、标签和无序配方造成的重叠。两条配方若分别限定于不同合成台，即使形状相同也可共存。空配方、尺寸无效、越权引用和重复 ID 均拒绝。

### 燃料工站

声明 `fuels` 后，`slots` 必须依次给出原料槽和燃料槽的容量，配方 `inputs` 只写一项原料。以下片段假设本包已登记相应物品和标签。

```json
{
  "format": 1,
  "stations": [{
    "id": "shore:station:kiln", "slots": [64, 64], "output": 64,
    "fuels": [
      { "item": "shore:item:peat", "ticks": 900 },
      { "tag": "shore:tag:kindling", "ticks": 300 }
    ]
  }],
  "processes": [{
    "id": "shore:process:fire_brick", "station": "shore:station:kiln",
    "inputs": [{ "item": "shore:item:clay", "count": 1 }],
    "output": { "item": "shore:item:brick", "count": 1 },
    "ticks": 600, "experienceHundredths": 35
  }]
}
```

`fuels` 是非空数组。每项只指定一种 `item` 或 `tag`，以及每件燃料可燃烧的固定步数 `ticks`（1–65535）。展开标签后同一物品只能出现一次。空表、重叠、无效引用、步数或槽数错误都会导致整包加载失败。

手动可将任意合法物品放入原料槽，快捷移动只向该槽送入配方材料。燃料槽始终只收已登记的燃料。原料足够且产物放得下时才点火，每次消耗一件燃料，点火当步即开始加工。燃烧期间即使缺料或输出堵塞也会消耗余火。更换原料种类或取走原料会清空加工进度，补充相同原料保留进度。余火耗尽且无法续燃时，每步回退两步进度，最低为零。

`experienceHundredths` 是每次完成加工的经验值，单位为 0.01 点，取值 0–65535，省略时为零。只有燃料工站可以设为正数。设备按配方 ID 分别保存有经验奖励的加工次数。输送器取走成品时保留这些计数。玩家领取成品或在生存模式拆除设备时，宿主按每条配方的次数乘以该配方的经验值，分别发放整数部分并独立按小数部分的概率进一，随后清空全部计数。例如两条配方分别累计 0.45 和 1.05 点时，必得 1 点，另有两次独立的机会各得 1 点，概率分别为 45% 和 5%。进度、余火和各配方计数随设备保存。载入时拒绝零次记录、不属于该工站的配方和无经验奖励的配方记录。

若开局配置 `starts[].station` 引用燃料工站且游戏启用了电路，`circuit.machine` 对应的方块必须在 `blockUses` 中声明 `kind: "processing"`，并引用同一工站。缺少绑定或引用不匹配时宿主拒绝创建会话。其他方块可以绑定各自的燃料工站，不需要电路。

### 使用方块

在 `data/workshop.json` 的可选 `blockUses` 数组中声明用途。每行的 `block` 必须指向本包有完整 `definition` 的方块。一个方块只能绑定一次。下面的例子假定包 `coast` 已定义这三个方块和一台压制机。

```json
{
  "format": 1,
  "blockUses": [
    { "block": "coast:block:bench", "kind": "crafting" },
    { "block": "coast:block:crate", "kind": "storage", "slots": 18, "facePlayer": true, "requiresClearTop": true },
    { "block": "coast:block:press", "kind": "processing", "station": "coast:station:press" }
  ]
}
```

| kind | 必填的专用字段 | 用途 |
| --- | --- | --- |
| `crafting` | 无 | 请求使用合成台。 |
| `storage` | `slots` 为 1–54 的整数 | 指定每个储物实例的格数。若同时设置 `"paired": true`，每半为 1–27 格，另须设置 `"facePlayer": true`。见[成对储物](simulation.md#成对储物)。 |
| `processing` | `station` 为本包或直接依赖已注册的工站 ID | 选择加工规则和槽位。 |

储物方块可声明布尔值 `requiresClearTop`，默认 `false`。设为 `true` 时，正上方的不透明完整方块阻挡玩家使用，玻璃等非不透明材质不阻挡。检查只影响玩家，输送器仍能工作。容量和内容属于对应维度、位置和方块实例。多个包可以同时提供储物方块，无需将方块列入电路。装有物品时拒绝直接叠放替换原格，例如将单层储物台阶叠成双层。流动和燃烧模拟尚不能搬运库存，因此开启流动时不可把 `layers.liquid` 同时声明为储物方块，`fire.fuel` 中的方块也不可绑定储物。遇到冲突时宿主拒绝创建会话。

三种用途都可写布尔值 `facePlayer`，默认 `false`。设为 `true` 时，放置的正面朝向玩家。方块初态须含 `facing`，且每组其他属性都要能搭配 `north`、`east`、`south`、`west`。物品的 `places.properties` 仍须完整填写。未知字段、使用其他用途的专用字段、重复绑定、缺少状态或无效引用都会使整包加载失败，保留先前的世界配置。

用途只声明玩家使用目标时请求的操作。宿主根据准星、距离、权限和当前方块实例决定能否访问。操作被拒绝时不会继续放置手中物品。潜行时持有可放置物品可贴面放置。绑定本身不授予读取库存、执行脚本或调用任意命令的权限。3 × 3 配方通过[宿主操作](simulation.md#按准星使用方块)处理。手动摆放和取出产物使用[个人操作](simulation.md#工作台个人操作)。生存角色可[存取容器](simulation.md#储物面板)，也可通过加工面板放入原料、补充燃料和取出成品。产出槽只允许取出。

### 物品栏操作

宿主掌管光标上的物品，菜单只提交格号和输入意图。地址为槽组和从零开始的位置。click 取放整组，right 为真时取上半组或放一个。spread 对一次拖动的不同目标平均分配或逐格放一个。gather 补齐同类物品，hotbar 交换指定快捷栏，throw 仅丢弃一个或整组。clone 复制一个槽位，palette 按已注册的可放置物品 ID 领取整组，spread 的 fill 选项为相同物品或空格补满整组。这三种复制操作仅限有物品操作权限的创造角色。consolidate 按光标物品将同类堆叠集中到背包主区前部，无法容纳的余量保留原位。settle 在关闭时归还余量。堆叠上限来自物品定义，耐久度不同不能合并。非法地址及未授权指令整笔拒绝。包内面板不能直接调用这些命令。

生存物品栏的配方书从当前包组合读取 2 × 2 配方。固定配方保留空格，无序配方按声明顺序展示，标签可匹配任一成员。查询只给出预览，不移动物品。选择时宿主按配方 ID 重新校验背包与合成格，满足要求才摆放一份材料。原材料无处退回、物品不足或 ID 无效时整笔拒绝。产物和余料仍由合成操作发放。关闭生存物品栏会退回光标和合成材料，背包放不下的堆叠掉在脚下，掉落物已满则拒绝关闭。
