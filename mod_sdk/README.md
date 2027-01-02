# Craftverse Mod SDK

制作外部包请从 [外部包制作](cvpack.md) 的 Manifest V1 约定开始。完整项目参考独立仓库 [craftverse-mod-backpack](https://github.com/mattholy/craftverse-mod-backpack)。此 SDK 可单独复制，校验器和构建不需要背包仓库。内置界面和引擎回归包由游戏仓库维护，SDK 不再附带样例目录。

下文记录引擎数据契约、宿主能力和测试范围。独立服的支持范围见[面板安装](game.md#独立服安装包)。第三方 WASM 的运行仍受宿主限制。

## 通过 GitHub 发布

一个公开仓库维护一个稳定的包 ID。清单的 `repo` 填仓库根地址，例如 `https://github.com/mattholy/craftverse-mod-backpack`。保留此字段才能检查更新。客户端和独立服面板根据正式 Release 列出可选版本，默认选中 GitHub 标记的 Latest。列表最多读取前 1000 条发布记录。粘贴指定版本的 Release 链接可直接锁定该版本，包括列表之外的历史版本。联机补包始终按世界指定的版本和内容摘要验证。

1. 将 SDK 的 [cvdist.py](cvdist.py) 和 [publish-dist.yml](publish-dist.yml) 分别复制到 Mod 仓库的 `.github/cvdist.py` 和 `.github/workflows/publish-dist.yml`，随源码提交到默认分支。工作流需要仓库内容写权限，`cvpack.py` 会跳过根目录的 `.github/`。
2. 按[外部包制作](cvpack.md)打包，检查清单版本、文件名和标签三者一致。例如 `[1,0,3]` 对应 `backpack-1.0.3.cvpack` 和 `v1.0.3`。每段为 0 到 999999999 的十进制整数，不加前导零。
3. 在草稿 Release 中先上传唯一的 `.cvpack` 附件，再正式发布。工作流读取已发布原件，校验后追加到独立的 `dist` 分支。跳过预发布版和草稿。历史版本可在 Actions 中手动运行工作流，输入正式标签补齐。并发推送冲突时重跑失败的任务，禁止强推或覆盖同版本文件。
4. 确认 Actions 成功后，用仓库地址和指定版本链接分别安装，再检查旧版仍可用。要修复已发布内容，请升版。安装新版不会切换现有世界。

### dist 分支格式

分支根目录放 `index.json` 和每版的 `<id>-<X.Y.Z>.cvpack`。以下示例对应[随行背包的 dist 分支](https://github.com/mattholy/craftverse-mod-backpack/tree/dist)。`size` 为归档字节数，`sha256` 为归档原始字节的小写十六进制摘要。

```json
{
  "format": 1,
  "id": "backpack",
  "versions": {
    "1.0.3": {
      "file": "backpack-1.0.3.cvpack",
      "size": 6658,
      "sha256": "301e14528b6556127bd28a600427381d62ec7f21949189549a6e951683672987"
    }
  }
}
```

自建发布流程可执行 `python3 cvdist.py v1.0.3 附件目录 dist分支工作目录`，再一起提交并推送索引和新文件。附件目录只放这一版，工作目录保留旧索引和旧文件。相同版本只能重复发布完全一致的字节。

更新检查先读 `releases/latest`，版本没有提高时不会下载包。安装指定版本先核对 `releases/tags/vX.Y.Z`，再通过 GitHub Contents API 以 `ref=dist` 读取索引和对应原件。下载时会核对大小、SHA-256、清单 ID 和版本。若 Release 附带同名文件，还会比对其大小及可用摘要。索引缺失或校验失败时停止，不改装其他版本。请勿提供源码目录、普通 `.zip` 或自动生成的源码归档。

## 官方与第三方的接口边界

官方基础 Mod 的包 ID 为 `craftverse`。设计目标是让它与其他包使用同一套公开契约，允许独立玩法组合不依赖官方包。构建者可按[可玩根包草案](game.md)配置受信目录。示例 bay 扩展官方游戏，salt-coast 提供完整独立的工坊世界。下文逐项说明可验证的能力，内置示例在游戏中运行只证明该示例已接入。

采集、属性、进食、装备、效果、成长奖励、重生与引导见[生存数据草案](survival.md)。示例 mist 扩展官方玩法，shoal 提供独立的生存规则。

## 内容契约与版本边界

### 现在能验证什么

下表中的方块测试包只用于引擎回归。默认游戏没有加载这些示例包，示例名称和 ID 也不代表计划加入官方游戏的内容。

| 范围 | 可验证的行为 | 限制 |
| --- | --- | --- |
| 清单 1、纯数据方块草案 1 | 风鸣砖由 `workshop` 0.1.0 声明。文件名、命名空间、ID 和名称可静态校验。 | 原示例只有 `id` 和 `name`。可选 `definition` 见下文。登记成功不代表能在游戏中选择、放置或触发信号。 |
| UI 1、主题 1 | [随行背包](https://github.com/mattholy/craftverse-mod-backpack) 使用外部 Manifest V1。游戏内置的 `trail` 和 `pine` 使用受信目录。 | 宿主决定可见数据、操作、面板替换和停用。复制示例不会继承授权。 |
| 实验性 Mod ABI 1 | 钟示例覆盖受限信号、调度与私有状态接口。 | 不能修改任意方块或运行浏览器脚本。浏览器引擎 ABI 与 Mod ABI 分别升级。 |
| 世界、物品与工坊 | 引擎已有世界配方注册测试，游戏可使用物品栏与合成格。 | 独立服面板可安装带 game.json 的独立根包。物品、标签、配方、初始物资与设备见[工坊数据草案](workshop.md)。地表分层与有界地标见[根包声明](game.md)。 |

### 内容 ID

[内容 ID 的通用 Schema](schemas/content-id.schema.json) 校验包名、类型和本地名。各字段还须校验预期类型、依赖和目标是否存在。包名沿用清单的 id。依赖表仍用包名。内容引用必须包含两枚半角冒号，类型须与所在字段一致。普通加载入口拒绝旧两段名、未知类型和多余字段。

| 类型 | 示例和用途 |
| --- | --- |
| world | `craftverse:world:overworld`、`craftverse:world:nether`、`craftverse:world:end`，用于旅行、区块和状态隔离。扩展包能声明 `aerie:world:reef`。 |
| item | `craftverse:item:stone`，用于物品栏、配方和掉落。 |
| block | `craftverse:block:stone`，用于方块状态、材质、世界编辑和物品 places。 |
| entity | `craftverse:entity:grazer`，标识实体种类。个体仍由宿主分配运行时编号。 |
| structure | 自然生成的建筑或其它结构。默认世界尚未启用建筑生成。 |
| structure_segment | 预留给由方块和实体组成的结构组件。尚无组件加载接口。 |
| particle | 预留给粒子定义。当前没有粒子渲染接口。 |
| ui | 一套界面的全局 ID，例如 `backpack:ui:backpack`。其中子面板使用 `panel` 类别。 |
| permission | 宿主授权项。独立服使用 `server:permission:build` 管理建造、使用物品与旅行，使用 `server:permission:chat` 管理发送聊天消息。 |

已有配方类型包括 `dimension`、`template`、`biome`、`vegetation`、`resource`。工坊和生存采用 `tag`、`recipe`、`station`、`process`、`start`、`tool_kind`、`loot_table`、`attribute`、`effect`。客户端和设置使用 `panel`、`action`、`sound`、`hint`、`setting`。宿主使用 `save` 区分存档范围，同一世界 ID 可以出现在不同存档中。未来的世界渲染配置以完整 `world` ID 为绑定目标，当前不接受额外渲染字段。

权限也遵循三段式 ID。例如 `coast:permission:build` 与 `server:permission:build` 是两个不同的 ID。外部包可在 [Manifest V1](cvpack.md) 中声明自己的权限名。声明不会授予玩家权限，也不能覆盖宿主权限。当前独立服的玩家授权列表只接受上表中已实现的两项权限，列表整体替换，未知项、错误类别和重复项均拒绝。授权按玩家的完整公钥保存，不随世界包导出。

### 组合与引用规则

下列规则用于统一加载和后续迁移。制作包时只写现有 Schema 接受的字段。不要把世界配置、锁文件或宿主授权写进清单。

1. **选择包。** 根包是世界配置主动选用的普通包。默认游戏选择 `craftverse`，独立玩法可完全不选它。清单 1 的 `dependencies` 全部必需，`*` 表示任意兼容版本。当前没有可选依赖字段。可选联动应拆成单独的包，由用户选择是否启用，联动包明确依赖双方。
2. **标识内容。** 以完整 `<package>:<type>:<name>` 引用。包名和权限本地名使用 1–64 个 ASCII 小写字母、数字、下划线或中划线。其他类别的本地名以小写英文字母开头，后续允许小写英文字母、数字和下划线。显示名可翻译，不能用来查找内容。同名异包可以并存。同名方块和物品属于不同类别，放置关系须显式声明。运行时编号不得跨世界或直接充当存档 ID。
3. **解析引用。** 依赖先于使用者。若配方引用 `craftverse:item:spruce_log`，声明 `"dependencies": {"craftverse": "=0.1.0"}` 并检查该版本是否提供对应类别的定义。不得依赖恰好已加载的其他包。循环依赖、互斥版本、同包同版本的歧义来源、同类重复定义、跨命名空间冒写和失效引用均拒绝，失败不替换原世界目录。
4. **选择模板。** 世界选择完整模板 ID，模板指定起始实例，实例引用维度类型。官方标准模板为 `craftverse:template:standard`，从 `craftverse:world:overworld` 进入 `craftverse:dimension:surface`。新世界缺少模板、起始实例或维度时停止创建，不能自动补回官方包。旧世界保持原有依赖。
5. **限制覆盖。** 普通 Mod 不能靠加载顺序重定义他包玩法。资源包只替换已有资源，按优先级从低到高应用，停用后恢复下层。整合包只能组合依赖和覆盖允许的同类型配置。UI 替换须单独获准。安装、启用和授予脚本能力是三个独立决定。
6. **执行操作。** 客户端只提交意图。世界宿主负责身份、角色权限、距离、槽位、材料及输出空间检查。无效请求不扣料、不发奖。内置来源、包名、面板 ID 和包排序都不能授予权限。
7. **重开世界。** 分别记录包版本、内容摘要、来源、引擎版本、生成器版本和保存格式。定义的状态与稳定 ID 一起恢复。缺少必要包、摘要不符、状态未知或生成器不兼容时保护原档，补齐依赖或显式迁移后再恢复写入。授权不随存档转移。

## 受信目录的内部清单

此处仅说明引擎受信目录中 `manifest.json` 的[内部 Schema](schemas/manifest.schema.json)。制作玩家安装的 `.cvpack` 时使用 [外部包制作](cvpack.md) 中的外部清单。必填字段为 format、type、id、name、version。版本用三段十进制数，每段最多九位，除 0 外不带前导零。可选 license 声明许可，engine 限制引擎 API，dependencies 和 conflicts 分别按包 ID 指定必要依赖和互斥版本。约束允许 `*`、完整版本（可带 `=`）、SemVer 的 `^` 或 `~` 加完整版本。

- `mod` 提供数据和默认资源。纯数据包省略 script。脚本声明必须列出能力和固定入口 scripts/main.wasm，声明不代表授权。
- `resource` 覆盖已有资源。
- `shader` 指定 graph 为 effects.json，只描述受限效果。
- `modpack` 至少声明一个依赖，可提供配置，无执行入口。

下面的制作步骤和 validate.py 专用于带方块的 Mod。它只检查清单和方块，不会校验工坊数据或只提供配方的附加包。其他清单可用支持 Draft 2020-12 的校验器单独检查。

## 用 Codex 开始

在包含本目录的工作区打开 Codex。也可以把本目录单独交给其他编程助手，指定 [AGENTS.md](AGENTS.md) 为入口。下面的任务可以直接使用。

> 阅读 SDK 的 AGENTS.md、README.md 和 cvpack.md。在独立目录中制作一个外部包。核对清单、声明和实际文件，报告生成的文件、校验结果及宿主尚未支持的能力。

## 方块定义与静态检查

下面演示如何在独立目录验证受信数据。使用 Python 3 和 jsonschema 4.18+。如未安装，可在虚拟环境中执行 `python3 -m pip install 'jsonschema>=4.18,<5'`。从 SDK 根目录执行以下步骤，确保 `my-mod` 尚不存在。

```sh
mkdir my-mod && mkdir -p my-mod/data/blocks
```

在 `my-mod/manifest.json` 写入受信目录的内部声明。

```json
{"format":1,"type":"mod","id":"coast","name":"海岸工坊","version":"1.0.0"}
```

在 `my-mod/data/blocks/salt_brick.json` 写入[方块定义](schemas/block.schema.json)。命名空间与包 ID 相同，末段是文件名去掉扩展名后的部分。

```json
{"id":"coast:block:salt_brick","name":"海盐砖"}
```

运行 `python3 validate.py my-mod` 检查清单和方块。这一步只登记身份与名称。要让方块可放置，需在同一文件中增加可选的 `definition`。

| 字段 | 取值与约束 |
| --- | --- |
| `model`、`color` | 模型见[组合方块模型](#组合方块模型)，颜色是 RGB 三个 0–255 整数字面量。 |
| `queue` | 不透明 `opaque`、裁剪 `cutout` 或半透明 `translucent`。 |
| `collision` | 按模型碰撞 `full` 或无碰撞 `empty`。独立于材质队列。 |
| `initial` | 完整的初始属性组合，必须恰好匹配一条状态记录。 |
| `states` | 1–256 条。每条含 `properties` 属性表与 `brightness` 发光值，发光值为 0–15 整数字面量。属性组合不能重复。 |

每条记录与初始状态使用相同的属性键，最多 8 个。无属性时用空对象。键以小写英文字母开头，键和值均为 1–32 个小写英文字母、数字或下划线组成的字符串。`facing` 限 `north`、`east`、`south`、`west`、`up`、`down`。只接受显式列出的组合。状态以完整方块 ID 和属性表标识，亮度从定义派生。

完整立方体仅有 `axis` 属性且声明了 `x`、`y`、`z` 三态时，命中东西面、上下表面、南北面分别沿 X、Y、Z 轴放置。物品 `places.properties` 必须引用已声明的状态。地标中沿单一水平方向延伸的长条沿长轴生成，其余使用初始状态。材质使用侧面、正端、负端三张图，端面随轴向转动。其他属性组合继续使用普通放置规则。

例如仅声明 `{"facing":"east","finish":"polished"}` 时，初始属性可使用这组值。把朝向改成 `north` 并保留 `polished`，校验应拒绝，因为该组合没有声明。改变属性顺序不改变含义。

`validate.py` 在 Schema 之外检查文件名、命名空间、属性集合、初始引用和重复组合。成功时退出码为 0 并打印包 ID 与方块数。失败时退出码为 1，标准错误输出含 `code` 的 JSON，字段结构错误还会标出 `field`。静态校验不会运行包内代码，也不会把方块加入可玩世界。独立服使用[面板安装入口](game.md#独立服安装包)。若方块没有完整定义和关联物品，注册后也无法放置。

## 实验性 Mod ABI 1

引擎测试使用 WAT 编写的钟。打包时需编译成二进制 `scripts/main.wasm`。这里的版本与引擎本身对浏览器导出的 ABI 分开维护。

- 仅用整数。导出不可变的 `cv_abi: i32 = 1` 和 `on_signal(i64, i32) -> ()`。参数依次为当前模拟 tick 的 64 位原始位和 0 到 255 的信号值。模块不能有 start 段。
- 可导入 `cv1.schedule(i32, i32) -> ()`，依次传入延迟（1 到 1200 tick）和信号值（0 到 255）。命令只发回本包。越界或执行异常丢弃本次全部命令。
- 每次回调重新实例化，内存和可变全局变量不跨回调保留。钟收到非零信号时，在下一 tick 把数值减一发回，降到零时停止。

钟的清单声明了接收信号所需的 `events` 和发送延时命令所需的 `schedule`。只有权威宿主逐包确认后才能执行。变更版本、来源、内容摘要或能力集合后必须重新授权。未开放文件、网络、DOM、跨包调用和共享内存。

ABI 1 原型限制每个模块二进制不超过 256 KiB，最多一块 1 MiB 线性内存和一张 1024 项的表。每次回调最多 32 条命令，解释器预算为 100000 个 Wasmi fuel 单位。超限时整批丢弃。预算按解释器执行成本计量，与墙钟时间无固定换算关系。

### 私有状态

声明并获准使用 `state` 后，可导入 `cv1.state_get(i32) -> i64` 和 `cv1.state_set(i32, i64) -> ()`。每个世界为每个锁定包提供 16 个初值为零的槽，索引为 0 到 15。回调可以读到自己刚写的值。越界访问、解释器异常或调度器无法容纳整批命令时，本次回调的状态改动和命令一并作废。

状态随世界保存。授权和代码不写入存档，重载须重新提供授权。包来源、版本或摘要发生变化时，旧状态不会自动移交给新包。

## 声明式游戏界面 UI 1

主菜单中的内容管理入口负责安装、删除、导入和导出。新建或配置已有世界时分别启用模组与资源。切换世界会读取各自的选择。

可安装的外部包遵循 [外部包制作](cvpack.md)。下表描述面板与主题的 JSON 数据契约。面板只能替换宿主明确开放的背包布局，主题层只允许已开放的样式变量。

| 用途 | 文件 | 格式 |
| --- | --- | --- |
| Mod 增加面板、绑定数据和操作 | `ui/panels.json` | [UI 1](schemas/ui.schema.json) |
| 资源包覆盖视觉样式 | 外部包为 `resources/ui/theme.json`，受信目录为 `ui/theme.json` | [主题 1](schemas/theme.schema.json) |

### 制作和检查

外部包使用 `python3 cvpack.py 源码目录 输出目录`。[清单](cvpack.md)中的 `default_locale` 指定默认语言。界面模组在 `localization/<default_locale>.json` 提供最多 2048 项，其他语言文件可选。制作受信目录时准备好内部清单和 UI 定义，并在 `localization/zh-CN.json` 和 `localization/en-US.json` 中提供面板引用的文字。受信目录的 `python3 validate_ui.py 路径` 要求两个语言文件都存在，各限 128 项。成功时输出包含 `ok` 和 `id` 的 JSON，失败时退出码为 1 并返回 `code`。

校验器检查清单、文件结构、命名空间、重复面板、语言键和基础布局约束。静态通过不能取得宿主授权，也不能证明游戏中已有对应数据、动作或可用版本。

### 面板与组件

每份 `ui/panels.json` 可在顶层给出 `包名:ui:界面名` 形式的 `id`。文档使用 `format: 1`，上限 32 KiB、8 个面板，每个面板最多 12 个组件。宿主总计最多注册 32 个面板。面板 ID 为 `包名:panel:面板名`。标题和标签使用包内语言键，键名以小写字母开头，仅含小写字母、数字、下划线，最多 48 个字符。英文只能翻译中文已有的键，每项为不超过 256 个 UTF-16 码元的非空纯文本。界面随浏览器语言变化，缺省回退中文。文本中的 HTML、表达式和插值语法均不执行。

| target | 展示位置 | 客户端为声明式界面模组提供的能力 |
| --- | --- | --- |
| `menu` | 保留注册，当前客户端不在主菜单展示 | 说明文字 |
| `hud` | 游玩时右上角，随暂停或 F1 隐藏 | `capacity` 读取背包已用格数百分比，禁止按钮和物品格 |
| `inventory` | 物品栏 | `backpack` 显示原背包的物品格 |
| `container` | 容器扩展区域 | `toggle` 展开或收起本包的 `details` 提示 |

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

受信目录中的 `resource` 包可提供 `ui/theme.json`。只允许 `format` 和非空的 `tokens`，文件上限 4 KiB。颜色用六位十六进制 RGB。背景 `surface` 和格子 `slot` 每个通道取 00 至 4F，强调色 `accent` 每通道取 A0 至 FF，圆角 `radius` 为 0 至 8 的整数像素。按从低到高的优先级逐项覆盖，未声明的值继承前一层。非法主题整层跳过。样式只影响工坊及游玩 HUD，身份和宿主提示使用原样式。

可玩世界的根包声明见 [game.md](game.md)。

### 组合方块模型

包作者在 `data/blocks/*.json` 的 `definition` 中声明模型。模型以 16 等分的局部坐标描述，同一状态用于显示、选取和碰撞。设置 `collision: "full"` 启用模型碰撞，`"empty"` 关闭碰撞。非立方体关闭碰撞后仍可选取，普通立方体沿用原有的穿透规则。

| model | 必要属性与行为 |
| --- | --- |
| slab | `type` 取 bottom、top、double，命中下半的顶面、上半的底面或经空隙对准相邻面时，同种半块可叠合。用 [stateTable](survival.md#采集) 声明双层掉落 |
| stairs | `facing` 取 north、east、south、west，`half` 取 bottom、top，沿玩家水平视线升高，点底面或侧面上半部倒置。同层前方与其朝向垂直的楼梯产生外角，后方产生内角，外角优先。侧面有同向延伸时保留直边 |
| fence | 立柱和横杆按四邻连接，碰撞高 1.5 格，瞄准按可见形状 |
| wall、pane | 按四邻同类和实心方块拼接，墙碰撞高 1.5 格 |
| door / signal_door | 两格高的铰链门。door 可手动或信号开关，signal_door 仅接受信号 |
| gate | 四向 facing，横向连接栅栏和墙。增加 open 和 powered 两个属性可启用手动开关与信号响应 |
| elements | `definition.elements` 为 1 至 9 个 `[x0,y0,z0,x1,y1,z1]`，各轴为 0 到 16 的整数且起点小于终点。可用四向 facing 旋转，原型朝北 |
| cross | 交叉面片，用于花草等剪裁材质 |

完整立方体可以在 definition 中声明 `"fallDelay": 6`。数值是失去支撑后等待的宿主模拟步数，取值为 1–255，每秒 60 步。省略时保持固定。仅支持 cube、full，须由同包唯一一个无耐久的可放置物品对应。与设备、容器、作物、流体、火源或电路绑定冲突时拒绝加载，宿主不会把设备库存当普通方块移动。

放置或下方方块改变后，宿主检查下方是否为空气或液体。倒计时结束前补回支撑可取消下落。下落时原格清空，依附的门和挂件按失去支撑处理。下落方块沿用统一的重力加速度和介质阻力，浮力始终为零。穿过液体时只替换落点所在格的液体。碰撞面未达到格顶、目标格被占用或角色阻挡落地时，改为掉落一份对应物品，跳过[采收掉落表](survival.md#采集)。掉落队列已满就等待重试。每个维度最多同时移动 256 个方块，超出时留在原位等待。区块卸载暂停模拟，存档保留倒计时、原方块状态、位置和速度。只响应实际编辑，不主动扫描和改变天然地形。

用 `cargo test --locked -p craftverse-session --lib falling_tests` 复验。样例将 bay 的砖和独立根包 shoal 的盐砖分别声明为延迟 3 步的下落方块。后者移除了盐砖原有的点火和返程用途。两者共用生存放置、失去支撑、保存及重新加载流程。

栅栏可在 definition 中声明 `"fenceGroup": "shoal:fence_group:reed"`。包内首次使用本命名空间的组名即声明该组，名称最多 64 字符。也可引用直接依赖包已声明的组。相邻栅栏只在组相同或双方都省略时连接。组名类型不符、引用未知组或未声明依赖、在其他模型上设置分组都会使宿主拒绝加载。单包静态检查仅验证引用格式和依赖声明。

栅栏也连接完整碰撞方块、双层台阶、楼梯的高背面和栅栏门两端。单层台阶、墙和玻璃板不会拉出横杆。完整立方体可在 definition 中设置 `"noFenceSupport": true` 阻止连接。该字段只适用于 cube 模型。连接随邻格变化，不写入存档。

用 `cargo test --locked -p craftverse-session --lib fence` 复验。测试把 bay 的砖声明为加入直接依赖的 `craftverse:fence_group:wood`，在独立根包 shoal 中给盐砖指定 `shoal:fence_group:reed`。两套包都用生存操作跨区块放置、重开、拆除并检查横杆、碰撞和掉落。测试还覆盖未声明依赖、未知组和错误模型的拒载。

双格门用 `collision: "full"`，声明 facing 四向、half（lower、upper）、hinge（left、right）、open 和 powered（均为字符串 false、true）共 64 种组合。初始和物品放置状态须为下半、关闭且未供电。每种可放置的门用一个无耐久物品绑定，失去支撑时掉落该物品一件。正常采收按工坊规则结算一次。缺少状态、重复物品绑定、兼作面板或其他机关会拒载。参见[门定义](../game/content/data/blocks/oak_door.json)。

放置需要下方有完整顶面、上方空一格。朝向随视线，优先与同向相邻门配对，再按两侧支撑和点击位置选铰链。瞄准任一半使用均检查使用权限。开关保留 3/16 格厚的门扇，目标位置有角色或生物时拒绝转动，信号变化受阻会重试。两格同时放置、转动、拆除并共享受电状态。三面材质行的前两张图分别供下半、上半使用。无电路的根包也能手动开关 door。电路规则见[模拟](simulation.md)。

可在主仓库用 `cargo test --locked -p craftverse-session --lib -- door_tests guest_door` 复验。[样例](../game/engine/session/src/materials/door_tests.rs)用 bay 和无电路的 shoal 分别给砖块声明门模型，验证跨区段放置、重开、拆除、权限和状态缺失拒载。

落地与壁挂共用一个物品时，在落地方块的 definition 添加 `"wallVariant":"包名:block:壁挂方块名"`。两种形态须为同一包内的 elements 模型，使用 empty 碰撞。落地形态的属性为空，壁挂形态只有 facing 四向，朝北模型贴在格子的南边。每个壁挂形态只能被一个落地方块引用，不能再绑定其他壁挂形态。受信玩法中用唯一一个无耐久物品放置落地形态，不单独提供壁挂物品。两种形态均不能兼作面板、电路设备、工具变换目标或作物。无效引用、缺少朝向、重复绑定会拒载。

放在顶面需要中心支撑，放在侧面需要完整支撑面。底面、双格门扇和无碰撞模型不能提供支撑，放置失败不扣料。朝向取命中面的外法线。模型可被瞄准，角色能穿过。亮度由各自状态的 brightness 决定。直接挖掘的掉落分别由工坊定义，生存挖掉支撑、支撑烧毁或流体冲掉时按绑定物品回收一件。创造模式拆支撑直接移除附着物。拆支撑与移除附着物一起提交，空间不足时拒绝，流体稍后重试。参见[落地](../game/content/data/blocks/torch.json)和[壁挂](../game/content/data/blocks/wall_torch.json)示例。

壁挂形态的侧面贴图在每个盒子水平居中，纵向从整个模型最低处向上连续取样，可让错开的盒子共用一张直立贴图。顶面和底面居中取样。

在主仓库运行 `cargo test --locked -p craftverse-session --lib -- mount_tests guest_torch`。[样例](../game/engine/session/src/materials/mount_tests.rs)分别用 bay 附加包和 shoal 独立包为同一个物品声明落地和壁挂模型，验证缺失引用拒载、跨区块放置、重开存档和回收。

栅栏门只有 facing 时保留固定模型。可开关的门使用 `collision: "full"`，声明 facing 四向、open 和 powered 各取字符串 true、false 的全部 16 种组合。初始状态和物品放置状态的 open、powered 均为 false。举例可参考 `{"facing":"north","open":"false","powered":"false"}`。不允许只声明一个开关属性、缺少组合、同时绑定方块面板或用作其他电路元件。in_wall 由侧面墙体实时推导，无需存储。

有使用权限的玩家可瞄准门扇切换开关。手动打开时门扇朝远离玩家的方向折叠，打开后中间可通行，仍可瞄准两侧门扇。门两侧任一侧接墙时模型降低 3/16 格，关闭碰撞保持 1.5 格高。门内有角色或生物时拒绝手动关闭。[电路](simulation.md)存在时玩家放置的门占用一个接收端口，供电变化才切换开关，断电受阻时等通道清空再关。没有电路的根包仍可手动使用。

在主仓库运行 `cargo test --locked -p craftverse-session --lib gate`。在[栅栏门样例](../game/engine/session/src/materials/gate_tests.rs)中，bay 将砖声明为门，shoal 将盐砖声明为门并移除根包电路。两者均验证放置、手动开门、重载、关门、再开门后挖回和缺失状态拒载。官方内容另验拉杆供电、手动覆盖和通行受阻。

楼梯、台阶和栅栏门须声明全部方向或层次组合。非法坐标、缺少组合或把 elements 数组用于其他模型会使包加载失败。连接由宿主按邻格求值，存档只记录声明的状态。模型不自动添加机关、掉落、作物生长等玩法。

运行 `cargo test -p craftverse-session --lib materials::model_tests` 可复验独立根包。测试把 `shoal:block:salt_brick` 定义为台阶，经过宿主放置两次、合并、保存区域并重新载入。

运行 `cargo test --locked -p craftverse-session --lib materials::stair_tests` 复验[楼梯样例](../game/engine/session/src/materials/stair_tests.rs)。受信附加包 bay 和独立根包 shoal 使用相同的八态定义与放置规则。测试跨区放置两种朝向，重开后拆除转角邻居，检查直边恢复及一次掉落。缺少任一朝向与上下半的组合时拒绝加载。转角随邻格计算，包中不需要另存 shape 属性。
