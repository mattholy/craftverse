# Craftverse Mod SDK

**扩展清单 1**。这个目录可独立复制。引擎提供清单读取和实验性 WASM 宿主。独立服面板可安装[纯数据玩法和方块配色](game.md#独立服安装包)，客户端的「内容管理」可安装声明式界面和主题。第三方脚本运行和发布工具尚未开放。

## 官方与第三方的接口边界

官方基础 Mod 的包 ID 为 `craftverse`。设计目标是让它与其他包使用同一套公开契约，允许独立玩法组合不依赖官方包。构建者可按[可玩根包草案](game.md)配置受信目录。示例 bay 扩展官方游戏，salt-coast 提供完整独立的工坊世界。下文逐项说明可验证的能力，内置示例在游戏中运行只证明该示例已接入。

采集、属性、进食、装备、效果、成长奖励、重生与引导见[生存数据草案](survival.md)。示例 mist 扩展官方玩法，shoal 提供独立的生存规则。

## 内容契约与版本边界

### 现在能验证什么

下表中的方块样例仅供 SDK 校验和引擎测试使用。默认游戏没有加载这些示例包，示例名称和 ID 也不代表计划加入官方游戏的内容。

| 范围 | 可验证的行为 | 限制 |
| --- | --- | --- |
| 清单 1、纯数据方块草案 1 | [风鸣砖](examples/wind-brick/data/blocks/wind_brick.json) 由 `workshop` 0.1.0 声明。文件名、命名空间、ID 和名称可静态校验。 | 原示例只有 `id` 和 `name`。可选 `definition` 见海盐砖示例。登记成功不代表能在游戏中选择、放置或触发信号。 |
| UI 1、主题 1 | `trail` 1.0.0 和 `pine` 1.0.0 可独立校验。内置副本可在设置中启用。 | 宿主决定可见数据、操作、面板替换和停用。复制示例不会继承授权。 |
| 实验性 Mod ABI 1 | 钟示例覆盖受限信号、调度与私有状态接口。 | 不能修改任意方块或运行浏览器脚本。浏览器引擎 ABI 与 Mod ABI 分别升级。 |
| 世界、物品与工坊 | 引擎已有世界配方注册测试，游戏可使用物品栏与合成格。 | 独立服面板可安装带 game.json 的独立根包。物品、标签、配方、初始物资与设备见[工坊数据草案](workshop.md)。地表分层与有界地标见[根包声明](game.md)。 |

### 内容 ID

[内容 ID 的通用 Schema](schemas/content-id.schema.json) 校验包名、类型和本地名。各字段还须校验预期类型、依赖和目标是否存在。包名沿用清单的 id。依赖表仍用包名。内容引用必须包含两枚半角冒号，类型须与所在字段一致。普通加载入口拒绝旧两段名、未知类型和多余字段。

| 类型 | 示例和用途 |
| --- | --- |
| world | `craftverse:world:overworld`、`craftverse:world:nether`、`craftverse:world:end`，用于旅行、区块和状态隔离。扩展包能声明 [aerie:world:reef](examples/aerie/data/worldgen.json)。 |
| item | `craftverse:item:stone`，用于物品栏、配方和掉落。 |
| block | `craftverse:block:stone`，用于方块状态、材质、世界编辑和物品 places。 |
| entity | `craftverse:entity:grazer`，标识实体种类。个体仍由宿主分配运行时编号。 |
| structure | 自然生成的建筑或其它结构。默认世界尚未启用建筑生成。 |
| structure_segment | 预留给由方块和实体组成的结构组件。尚无组件加载接口。 |
| particle | 预留给粒子定义。当前没有粒子渲染接口。 |
| permission | 宿主授权项。独立服使用 `server:permission:build` 管理建造、使用物品与旅行，使用 `server:permission:chat` 管理发送聊天消息。 |

已有配方类型包括 `dimension`、`template`、`biome`、`vegetation`、`resource`。工坊和生存采用 `tag`、`recipe`、`station`、`process`、`start`、`tool_kind`、`loot_table`、`attribute`、`effect`。客户端和设置使用 `panel`、`action`、`sound`、`hint`、`setting`。宿主使用 `save` 区分存档范围，同一世界 ID 可以出现在不同存档中。未来的世界渲染配置以完整 `world` ID 为绑定目标，当前不接受额外渲染字段。

权限也遵循三段式 ID。例如 `coast:permission:build` 与 `server:permission:build` 是两个不同的 ID。当前独立服只接受上表中已实现的两项权限，权限列表整体替换，未知项、错误类别和重复项均拒绝。包不能给玩家授予权限、覆盖宿主权限或自行注册新的权限处理器。授权按玩家的完整公钥保存，不随世界包导出。

### 组合与引用规则

下列规则用于统一加载和后续迁移。制作包时只写现有 Schema 接受的字段。不要把世界配置、锁文件或宿主授权写进清单。

1. **选择包。** 根包是世界配置主动选用的普通包。默认游戏选择 `craftverse`，独立玩法可完全不选它。清单 1 的 `dependencies` 全部必需，`*` 表示任意兼容版本。当前没有可选依赖字段。可选联动应拆成单独的包，由用户选择是否启用，联动包明确依赖双方。
2. **标识内容。** 以完整 `<package>:<type>:<name>` 引用。三段都以小写英文字母开头，后续允许小写英文字母、数字和下划线。显示名可翻译，不能用来查找内容。同名异包可以并存。同名方块和物品属于不同类别，放置关系须显式声明。运行时编号不得跨世界或直接充当存档 ID。
3. **解析引用。** 依赖先于使用者。若配方引用 `craftverse:item:spruce_log`，声明 `"dependencies": {"craftverse": "=0.1.0"}` 并检查该版本是否提供对应类别的定义。不得依赖恰好已加载的其他包。循环依赖、互斥版本、同包同版本的歧义来源、同类重复定义、跨命名空间冒写和失效引用均拒绝，失败不替换原世界目录。
4. **选择模板。** 世界选择完整模板 ID，模板指定起始实例，实例引用维度类型。官方标准模板为 `craftverse:template:standard`，从 `craftverse:world:overworld` 进入 `craftverse:dimension:surface`。新世界缺少模板、起始实例或维度时停止创建，不能自动补回官方包。旧世界保持原有依赖。
5. **限制覆盖。** 普通 Mod 不能靠加载顺序重定义他包玩法。资源包只替换已有资源，按优先级从低到高应用，停用后恢复下层。整合包只能组合依赖和覆盖允许的同类型配置。UI 替换须单独获准。安装、启用和授予脚本能力是三个独立决定。
6. **执行操作。** 客户端只提交意图。世界宿主负责身份、角色权限、距离、槽位、材料及输出空间检查。无效请求不扣料、不发奖。内置来源、包名、面板 ID 和包排序都不能授予权限。
7. **重开世界。** 分别记录包版本、内容摘要、来源、引擎版本、生成器版本和保存格式。定义的状态与稳定 ID 一起恢复。缺少必要包、摘要不符、状态未知或生成器不兼容时保护原档，补齐依赖或显式迁移后再恢复写入。授权不随存档转移。

## 四类扩展

[清单 Schema](schemas/manifest.schema.json) 和[正反例](examples/manifests.json)共用格式 1。必填字段为 format、type、id、name、version。版本用三段十进制数，每段最多九位，除 0 外不带前导零。可选 license 声明许可，engine 限制引擎 API，dependencies 和 conflicts 分别按包 ID 指定必要依赖和互斥版本。约束允许 `*`、完整版本（可带 `=`）、SemVer 的 `^` 或 `~` 加完整版本。

- `mod` 提供数据和默认资源。纯数据包省略 script。脚本声明必须列出能力和固定入口 scripts/main.wasm，声明不代表授权。
- `resource` 覆盖已有资源。
- `shader` 指定 graph 为 effects.json，只描述受限效果。
- `modpack` 至少声明一个依赖，可提供配置，无执行入口。

下面的制作步骤和 validate.py 专用于带方块的 Mod。它只检查清单和方块，不会校验工坊数据或只提供配方的附加包。其他清单可用支持 Draft 2020-12 的校验器单独检查。

## 用 Codex 开始

在包含本目录的工作区打开 Codex。也可以把本目录单独交给其他编程助手，指定 [AGENTS.md](AGENTS.md) 为入口。下面的任务可以直接使用。

> 阅读 SDK 的 AGENTS.md 和 README.md。以 examples/wind-brick 为模板，在 SDK 根目录下新建 my-mod/，包 ID 用 coast，显示名为海岸工坊，添加一个名为海盐砖的方块 coast:block:salt_brick。保留原示例，在新目录上运行文档中的静态检查，报告生成的文件和结果。

## 手动制作

从本目录执行 `cp -R examples/wind-brick my-mod`，使用尚不存在的目标目录。修改两份文件。

| 文件 | 示例 | 修改规则 |
| --- | --- | --- |
| [manifest.json](examples/wind-brick/manifest.json) | `workshop` | 设置包 ID、显示名和版本，保留格式版本与类型。见[清单 Schema](schemas/manifest.schema.json) |
| [data/blocks/wind_brick.json](examples/wind-brick/data/blocks/wind_brick.json) | `workshop:block:wind_brick` | 第一段与包 ID 一致，中间段为 block，末段与文件名去掉 .json 后一致。见[方块 Schema](schemas/block.schema.json) |

例如 `coast:block:salt_brick` 对应 `data/blocks/salt_brick.json`。这个最小示例只定义方块身份和名称。它不包含纹理、发光或信号逻辑。

## 方块定义与静态检查

用 Python 3 和 jsonschema 4.18+。如未安装，可在虚拟环境中执行 `python3 -m pip install 'jsonschema>=4.18,<5'`。在独立 SDK 根目录运行以下命令，把示例目录换成自己的副本即可检查新包。

```sh
python3 validate.py examples/wind-brick
python3 validate.py examples/salt-brick
```

[最小清单示例](examples/wind-brick/manifest.json) 只登记身份与名称。[海盐砖](examples/salt-brick/data/blocks/salt_brick.json) 在同一文件中增加可选的 `definition`。只有提供完整定义的方块才有可解析的放置状态。旧版校验器可能不认识该字段。下面是当前实验性契约，清单格式仍为 1。

| 字段 | 取值与约束 |
| --- | --- |
| `model`、`color` | 模型见[组合方块模型](#组合方块模型)，颜色是 RGB 三个 0–255 整数字面量。 |
| `queue` | 不透明 `opaque`、裁剪 `cutout` 或半透明 `translucent`。 |
| `collision` | 按模型碰撞 `full` 或无碰撞 `empty`。独立于材质队列。 |
| `initial` | 完整的初始属性组合，必须恰好匹配一条状态记录。 |
| `states` | 1–256 条。每条含 `properties` 属性表与 `brightness` 发光值，发光值为 0–15 整数字面量。属性组合不能重复。 |

每条记录与初始状态使用相同的属性键，最多 8 个。无属性时用空对象。键以小写英文字母开头，键和值均为 1–32 个小写英文字母、数字或下划线组成的字符串。`facing` 限 `north`、`east`、`south`、`west`、`up`、`down`。只接受显式列出的组合。状态以完整方块 ID 和属性表标识，亮度从定义派生。

例如海盐砖的 `{"facing":"east","finish":"polished"}` 发光值为 6。复制示例，把初始属性改成这组值，校验应通过。再把朝向改成 `north` 并保留 `polished`，校验应拒绝，因为该组合没有声明。改变属性顺序不改变含义。

`validate.py` 在 Schema 之外检查文件名、命名空间、属性集合、初始引用和重复组合。成功时退出码为 0 并打印包 ID 与方块数。失败时退出码为 1，标准错误输出含 `code` 的 JSON，字段结构错误还会标出 `field`。静态校验不会运行包内代码，也不会把方块加入可玩世界。独立服使用[面板安装入口](game.md#独立服安装包)。若方块没有完整定义和关联物品，注册后也无法放置。

## 实验性 Mod ABI 1

[钟的 WAT 源码](examples/bell/main.wat)用于引擎测试。打包时需编译成二进制 `scripts/main.wasm`。这里的版本与引擎本身对浏览器导出的 ABI 分开维护。

- 仅用整数。导出不可变的 `cv_abi: i32 = 1` 和 `on_signal(i64, i32) -> ()`。参数依次为当前模拟 tick 的 64 位原始位和 0 到 255 的信号值。模块不能有 start 段。
- 可导入 `cv1.schedule(i32, i32) -> ()`，依次传入延迟（1 到 1200 tick）和信号值（0 到 255）。命令只发回本包。越界或执行异常丢弃本次全部命令。
- 每次回调重新实例化，内存和可变全局变量不跨回调保留。钟收到非零信号时，在下一 tick 把数值减一发回，降到零时停止。

[钟的清单](examples/bell/manifest.json)声明了接收信号所需的 `events` 和发送延时命令所需的 `schedule`。只有权威宿主逐包确认后才能执行。变更版本、来源、内容摘要或能力集合后必须重新授权。未开放文件、网络、DOM、跨包调用和共享内存。

ABI 1 原型限制每个模块二进制不超过 256 KiB，最多一块 1 MiB 线性内存和一张 1024 项的表。每次回调最多 32 条命令，解释器预算为 100000 个 Wasmi fuel 单位。超限时整批丢弃。预算按解释器执行成本计量，与墙钟时间无固定换算关系。

### 私有状态

声明并获准使用 `state` 后，可导入 `cv1.state_get(i32) -> i64` 和 `cv1.state_set(i32, i64) -> ()`。每个世界为每个锁定包提供 16 个初值为零的槽，索引为 0 到 15。回调可以读到自己刚写的值。越界访问、解释器异常或调度器无法容纳整批命令时，本次回调的状态改动和命令一并作废。

状态随世界保存。授权和代码不写入存档，重载须重新提供授权。包来源、版本或摘要发生变化时，旧状态不会自动移交给新包。

## 声明式游戏界面 UI 1

游戏预装了两套独立示例。主菜单「选项…」里的「内容管理」负责安装、删除、导入和导出。进入世界后按 Esc，在「世界设置」中启用或停用。切换世界会读取各自的选择。

客户端接受以下 UI 1 和主题 1 文件，单包合计不超过 256 KiB。

- 清单使用 `manifest.json`，仅支持 `format`、`type`、`id`、`name`、`version` 和可选的 `license`。标识最多 64 个字符，名称最多 96 个字符。不载入脚本和玩法数据。
- `mod` 使用 `ui/panels.json`、`localization/zh-CN.json` 与可选的 `localization/en-US.json`。启用时宿主检查下表中的绑定和背包替换冲突。禁止跨命名空间声明面板。
- `resource` 使用 `ui/theme.json`。按安装顺序覆盖全局界面主题。暂不接受方块贴图。
- GitHub 安装支持公开仓库根目录、指定分支下的包目录或导出的 JSON 文件。只读取上述文件。也可从本地一次多选这些 JSON 文件，或将每个相对路径作为键、对应 JSON 内容作为值，合并为一个 JSON 对象导入。导出使用相同格式，不包含世界选择记录。
- 复验独立包可运行 `pnpm exec playwright test tests/ui.spec.js`。测试以独立命名空间安装 HUD 和主题，在两个世界间验证启用、重载和停用，GitHub 文件响应由测试拦截。

| 用途 | 示例文件 | 格式 |
| --- | --- | --- |
| Mod 增加面板、绑定数据和操作 | [trail/ui/panels.json](examples/trail/ui/panels.json) | [UI 1](schemas/ui.schema.json) |
| 资源包覆盖视觉样式 | [pine/ui/theme.json](examples/pine/ui/theme.json) | [主题 1](schemas/theme.schema.json) |

### 制作和检查

在 SDK 根目录沿用上文的 Python 环境。复制到尚未使用的新目录，保留原始示例。

```sh
python3 validate_ui.py examples/trail
python3 validate_ui.py examples/pine
cp -R examples/trail my-ui
```

修改 `my-ui/manifest.json` 的 id、name、version，将 `my-ui/ui/panels.json` 中每个面板 ID 的前缀改为新包 ID，保留 `replace` 的目标 ID。把背包的 `columns` 改成 4，在 [中文](examples/trail/localization/zh-CN.json)和[英文](examples/trail/localization/en-US.json)的对应副本里同步更新说明。运行 `python3 validate_ui.py my-ui`。成功时输出包含 `ok` 和 `id` 的 JSON，失败时退出码为 1 并返回 `code`。

校验器检查清单、文件结构、命名空间、重复面板、语言键和基础布局约束。静态通过不能取得宿主授权，也不能证明游戏中已有对应数据、动作或可用版本。

### 面板与组件

每份 `ui/panels.json` 使用 `format: 1`，上限 32 KiB、8 个面板，每个面板最多 12 个组件。宿主总计最多注册 32 个面板。面板 ID 为 `包名:面板名`。标题和标签使用包内语言键，键名以小写字母开头，仅含小写字母、数字、下划线，最多 48 个字符。两个语言文件用相同的键，最多 128 项，每项为不超过 256 个 UTF-16 码元的纯文本。界面随浏览器语言变化，缺省回退中文。文本中的 HTML、表达式和插值语法均不执行。

| target | 展示位置 | 行囊助手获准使用的能力 |
| --- | --- | --- |
| `menu` | 保留注册，当前客户端不在主菜单展示 | 说明文字 |
| `hud` | 游玩时右上角，随暂停或 F1 隐藏 | `capacity` 读取背包已用格数百分比，禁止按钮和物品格 |
| `inventory` | 物品栏 | `backpack` 显示原背包的物品格 |
| `container` | 容器扩展区域 | `toggle` 展开或收起示例的 `details` 提示 |

| type | 字段 | 行为 |
| --- | --- | --- |
| `text` | `label` | 显示语言键对应的文字 |
| `icon` | `pixels` | 64 位 0/1 字符串按行绘制 8 × 8 装饰图案，1 使用主题强调色 |
| `progress` | `label`、`bind` | 宿主读取实时数值，显示范围 0 至 100 |
| `slots` | `bind`、`columns` | 按原顺序排列获准访问的物品格，每行 1 至 9 格，交易仍由游戏处理 |
| `button` | `label`、`action` | 请求宿主执行本包在该区域获准的操作，点击时再次检查可用性 |

同一面板不能重复绑定同组格子。默认追加面板。只有宿主另行允许时，`inventory` 面板可以用 `"replace": "craftverse:panel:backpack"` 替换背包布局，且必须保留一组背包格。一个目标同时只接受一个替换，冲突时拒绝后来的整份定义。停用后恢复原布局，物品仍归当前角色。

宿主逐包、逐区域提供数据和操作。文件里写入绑定名不会创建能力。其他包不能自动继承示例权限。这里没有 DOM、脚本、任意 CSS、任意 URL、身份管理、授权对话框或存档操作接口。界面授权独立于 WASM ABI 1。

### 资源包主题

`resource` 包可提供 `ui/theme.json`。只允许 `format` 和非空的 `tokens`，文件上限 4 KiB。颜色用六位十六进制 RGB。背景 `surface` 和格子 `slot` 每个通道取 00 至 4F，强调色 `accent` 每通道取 A0 至 FF，圆角 `radius` 为 0 至 8 的整数像素。按从低到高的优先级逐项覆盖，未声明的值继承前一层。非法主题整层跳过。样式只影响工坊及游玩 HUD，身份和宿主提示使用原样式。

可玩世界的根包声明见 [game.md](game.md)。

### 组合方块模型

包作者在 `data/blocks/*.json` 的 `definition` 中声明模型。模型以 16 等分的局部坐标描述，同一状态用于显示、选取和碰撞。设置 `collision: "full"` 启用模型碰撞，`"empty"` 关闭碰撞。非立方体关闭碰撞后仍可选取，普通立方体沿用原有的穿透规则。

| model | 必要属性与行为 |
| --- | --- |
| slab | `type` 取 bottom、top、double，同 ID 的两半可叠合 |
| stairs | `facing` 取 north、east、south、west，`half` 取 bottom、top，同层邻接决定内外角 |
| fence、wall、pane | 按四邻同类和实心方块拼接，栅栏和墙碰撞高 1.5 格 |
| gate | 四向 facing，横向连接栅栏和墙 |
| elements | `definition.elements` 为 1 至 9 个 `[x0,y0,z0,x1,y1,z1]`，各轴为 0 到 16 的整数且起点小于终点。可用四向 facing 旋转，原型朝北 |
| cross | 交叉面片，用于花草等剪裁材质 |

楼梯、台阶和栅栏门须声明全部方向或层次组合。非法坐标、缺少组合或把 elements 数组用于其他模型会使包加载失败。连接由宿主按邻格求值，存档只记录声明的状态。模型不自动添加机关、掉落、作物生长等玩法。

运行 `cargo test -p craftverse-session --lib materials::model_tests` 可复验独立根包。在不加载官方包的情况下，测试仅修改 `shoal:block:salt_brick` 的定义和物品放置状态，经过宿主放置两次、合并台阶、保存区域并重新载入。
