# Craftverse 官方基础 Mod

[清单](manifest.json) 的包 ID 为 `craftverse`。目标是让官方内容与第三方 Mod 使用同一套公开接口。[工坊](data/workshop.json) 与方块、世界配方共用包加载器。原 [初始物资](starter.json)、[合成](recipes.json) 和[砖窑](kiln.json) 只供旧档比对。[开局配置](game.json)、[界面](ui.json)与包内翻译按[根包契约](../../mod_sdk/game.md)挂载。

[工坊草案](../../mod_sdk/workshop.md) 按世界登记物品、放置状态、标签、合成、加工、工作站与开局配置。运行 `cargo test --locked -p craftverse-content --test blocks` 和 `pnpm test:replay` 对照官方、海岸单独运行、依赖双方的附加包与失败回滚。默认根包声明 `craftverse:starter`，安装和选择外部包尚未开放。

## 方块目录

默认世界只加载所选基础包。SDK 的注册样例与独立测试玩法不扩充官方方块目录。开发时用现有方块验证交互，将需要额外包的测试放在独立配置中。旧方块的稳定 ID 按原包锁恢复，显示名和材质文件名不决定存档映射。

`official_package` 将 `data/blocks/` 下的方块定义与世界配方交给同一包加载器。每个文件的字段约束见 [SDK](../../mod_sdk/README.md#方块定义与静态检查)。运行 `python3 mod_sdk/validate.py game/content` 校验官方方块，再运行 `cargo test --locked -p craftverse-content --test blocks` 对照内嵌包与独立海盐砖的状态和回滚行为。新世界通过群系绑定生成方块，迁移前的行为见[兼容基线](../../docs/content-compatibility.md)。

## 生存、装置与角色模式

[世界模拟与权限契约](../../mod_sdk/simulation.md) 说明 game.json 的声明方式和加载限制。可在本地创建种子 42 的创造世界，按 E 搜索装置并逐块放置。

- 把石头按钮、两段红石线、橡木门在平地上排成直线，给门上方留一格。右键或 R 按按钮，收到 13 级信号的门会打开。90 步后电源关闭。门内有人时推迟关闭。
- 沿 +X 依次放置箱子、漏斗、熔炉、漏斗、箱子。用 U 投入背包对应槽位的泥土和木板，用 O 从末端箱子取出砖块。R 转动设备的输出方向。通电会锁住漏斗。
- 生存中在泥土上播种小麦，近水或降雨且有日光和空间时生长。选中小麦，瞄准食草动物按 H 驯养，G 繁殖。选中两块石头按 T 交易。V 近战，B 投掷石头。选中小麦，瞄准空旷草地按 J 发起守卫挑战。产物通过背包的附近掉落物拾取。
- 按 Escape 暂停后切换角色模式。冒险限制挖放。旁观可飞行，暂停单机模拟。极限生存仅限生存角色，确认后锁定，死亡后无法复活。角色模式不改变世界创建时选择的基础模式。

## 内建方块材质

[默认映射](resources/default.json) 使用方块稳定 ID。单一文件名用于所有面，数组按侧面、顶面、底面排列。客户端按物品实际放置的方块生成快捷栏与背包图标。材质不参与世界配方、物品编号或存档校验。未匹配到贴图的方块保留包内颜色，独立玩法无需安装官方资源。

本机运行 `pnpm dev` 或构建后运行 `pnpm preview`，从 localhost 或 127.0.0.1 进入世界即可。每个面优先读 `resources/default/assets/<命名空间>/textures/block/<文件名>.png`。开发期间，缺少的文件由用户提供的 `resources/mc/` 同路径补齐。只有自制资源进入构建产物。玩家导入资源包另行开发。

例如把自制的彩色草顶放进 `resources/default/assets/craftverse/textures/block/grass_block_top.png`，重新进入世界即可在本机看到新顶面，侧面和底面仍可沿用临时贴图。映射中的 `#rrggbb` 仅给临时灰度图染色。发布前需补齐全部面并重新构建。当前每组使用 16 × 16 像素的三张图，纵向动画条只读第一帧，透明区域按不透明底色合成，最多绑定 85 组。缺面或解码失败时该方块回退到颜色。

## 世界模板与群系

[官方配方](world.json) 通过与外部数据包相同的 `Catalog::freeze` 接口注册。配方 v1 和地形生成器 v12 使用不同的版本号。以下命令在仓库根目录运行，只依赖仓库内的公开文件。

```sh
cargo test --locked -p craftverse-content
cargo run --locked --release -q -p craftverse-content --example atlas
pnpm test:replay
```

[固定样本](tests/fixtures/atlas.json) 每行记录实例 ID、群系 ID、XYZ 和可选地貌变体。种子 42 的标准模板有 73 种自然群系。另测 21 个地貌变体和 1 个空白预设。地貌变体取中心及 XZ 两轴各偏移 96 米的五处地表高差，低于 20 米为平地，20–54 米为丘陵，55 米起为崎岖地形。回放脚本对照原生与 Node WASM 的坐标、环境参数、群系和材料。

运行 `cargo test -p craftverse-session atlas_witnesses -- --nocapture`，在上表每个自然坐标生成实际区块。回放逐项核对表层或洞底衬层，并在邻近相同群系内核对声明的植被和矿物，打印坐标、环境值和方块 ID。空白预设单测。使用 `cargo test -p craftverse-session cave_band` 复核深层挖掘、跨高度加载与重开。

现有地貌以方块颜色、材质、植被和采集掉落区分。植被为单格代表物，新地质材料按采集表回收成现有建材。冰盖是固体，熔岩是发光的静态流体，尚未模拟流动或热伤害。深层按角色高度上下各 24 格加载，地表和编辑另外保留。

## 从模板创建独立世界

```rust
use craftverse_engine::terrain::{Generator, dimensions::Realm};
use craftverse_engine::coords::Block;

let catalog = craftverse_content::catalog();
let id = "save:demo".to_string().try_into().unwrap();
let realm = Realm::new(id, &catalog, "craftverse:standard", Generator::new(42)).unwrap();
let home = realm.get("craftverse:home").unwrap();
let floor = home.surface(36000, 0).unwrap();
assert_eq!(floor.at, Block([36000, -620, 0]));
let water = home.sample(Block([36000, -1, 0])).unwrap();
assert_ne!(floor.biome.unwrap().id, water.biome.unwrap().id);
```

| 实例                | 算法    | 垂直范围      | 采样语义                                   |
| ------------------- | ------- | ------------- | ------------------------------------------ |
| `craftverse:home`   | Terrain | [-1024, 3072) | 地表或海床，水体和洞穴按 XYZ 查询          |
| `craftverse:below`  | Cavern  | [-256, 256)   | 主空腔底面，熔岩面 Y=-64，无降水           |
| `craftverse:beyond` | Islands | [-256, 1024)  | 岛面，岛间空域没有地表                     |
| `craftverse:canvas` | Empty   | [-256, 1024)  | 仅属于 `craftverse:blank` 模板，无自动落点 |

每个世界由宿主分配唯一 ID。同一模板可以声明多个同类型实例。实例的 `salt` 与基础种子异或，0 保留原始种子。用 `scope()` 获取世界及实例 ID，按此隔离区块、编辑和缓存。保存 `recipe()` 的完整 JSON，在加载区块前调用 `verify()` 检查作用域、生成参数和目录快照。版本或依赖不匹配时停止加载，保留原数据。当前仅测试内存区块和配方回放。

## 规则与扩展

宿主提供受信任的包命名空间和 JSON，整批冻结后才能创建世界。类型可以复用引擎提供的算法。群系按 `targets` 注入指定维度，也可由维度的 `biomes` 引用。匹配栖息环境与闭区间后，先取最高优先级，再按稳定 ID 顺序和正权重抽样。温度使用十分之一摄氏度，湿度和区域变化指数取 0–1000。水域深度为整柱水深，洞穴深度从地面向下计算。

[注册测试](tests/catalog.rs) 包含外部维度、权重、乱序注册和多实例示例。当前为引擎数据接口。植被和资源字段只传递配方标识。浏览器装包、角色传送、动态流体和实机渲染尚待接入。

## 通过包清单注册世界

宿主把 `official_package(digest)` 和第三方包放入同一候选库，通过 `packs::Active::activate` 指定根包。纯数据 Mod 的 `data/worldgen.json` 使用上面的配方格式。指向其他包的群系、注入目标或维度类型必须在 manifest.json 中直接声明依赖，即使对方已经启用。配方里可选的 requires 也要在清单中声明。任何定义失败都会保留之前的启用集合、资源和目录。

- [Sage](tests/fixtures/packs/sage/data/worldgen.json) 和 [Amber](tests/fixtures/packs/amber/data/worldgen.json) 同时向主世界 Land 注入群系。前者还注册新的高地维度类型。
- [Trail 清单](tests/fixtures/packs/trail/manifest.json) 引用官方内容和 Sage。[模板](tests/fixtures/packs/trail/data/worldgen.json) 的 start 选择起始实例，spawn 可选，按 XYZ 指定脚部格。注册时检查脚部及上方一格在维度边界内。用 `Realm::start()` 取得实例及可选位置，宿主仍需按实际种子、区块和角色碰撞箱检查落点。
- `cargo test --locked -p craftverse-content --test packs` 复验注册、回滚和存档摘要。运行 `pnpm test:replay` 比较两种包顺序下的锁定清单、起始位置和 136 个陆地采样结果。示例使用测试摘要，没有下载或安装文件。

## 可玩群系

种子 42 的地表样本包括沙丘 (-12000, -8440)、草原 (-12000, -1053)、林地 (-12000, 8381) 和雪原 (-8150, 549)。运行 `cargo test -p craftverse-session ecology` 在样本周边两区块内核对实际生成的地表、植被和地下资源。独立组合 [dune](../../mod_sdk/examples/dune/data/worldgen.json) 向 shoal 注入风纹滩，正反加载顺序由 `pnpm test:packages` 回放。P08 和 P09 原始包按摘要保存在 history 中。

种子 42 的阶洞入口位于 (-12100, 62, -8290)，朝正 X 走下台阶。挖开木桶取得云根球和雪松木。木桶在这里是一次性物资，尚未实现可存取物品的容器。记录按格保存，重开不会重新发放。独立玩法 dune 在风纹砂塔旁生成可用潮凿开采的盐壳。

### 村址测量

运行 `cargo run --release -p craftverse-content --example survey`。在种子 42 的 (-2040,-1016) 周围试放，方窗左上角为局部坐标原点。输出 16 米网格中未进入最大可建区的地块索引、以米为单位的公共用地与宅地起点、去重道路长度和按中位高度平整的挖填总体积。所有试放都在副本中进行。

先排除水面、高差超过 3 米或存在超过 1 米台阶的地块。检查共享边能否通行，四邻接最大分量至少包含 205 个地块。再找一块 64 米见方的公共用地，预留 24 米见方的宅地，从公共用地逐格搜索道路，取有入口且挖填量较低的 12 处。此布局搜索使用 32 米网格，失败只说明该方案没有找到可用布局。

运行 `node scripts/survey.mjs` 可复测种子 0–99 的实际默认出生点。结果和失败地块保存在 `dist/survey/spawn.jsonl`。沿八个方向逐格步行搜索 300 步内的村址，另沿 12 条四邻接路线寻找草甸、干草原、森林三个气候核心。水体、高差超过一格会阻断路线，过渡带、海岸、洪泛区和岛屿不计，须在核心连续深入至少 64 米。每个目标单独从出生点出发。若起点在过渡带，抵达第二种核心才算换区。

步行成本按 60 Hz、每步 78/1024 米折算，逐格上取整。平地 14 步，下降 21 步，上升预留一次完整跳跃 48 步。按地形估算，未模拟树木、建筑、体力或玩家停顿。首轮四向 256 米通过 89 个，扩大到既定 300 米和八向后通过 96 个。75、80、86、93 号最大连通地块分别为 190、204、164、170。100 个种子均在 600 秒内找到三类核心。首个异区中位 62.8 秒，P90 为 162.5 秒，仅 22 个落在期望的 2–5 分钟内。

运行 `node scripts/survey.mjs wild` 复测荒野路线。0–99 号每个种子用独立抽样流选 10 个距离出生点至少 8192 米、海拔低于 400 米的普通内陆点，按与出生点相同的四邻接规则计时。先选点再寻路。以最近秩统计 1000 个结果，未找到路线按无穷大排在末尾。P46、P50、P86、P90 分别为 77.47、81.43、134.75、146.78 秒。94 号样本 4 (-13583,17609) 和 98 号样本 1 (7085,-13253) 在给定路线和时间预算内未找到异区，保留在 `dist/survey/wild.jsonl`。
