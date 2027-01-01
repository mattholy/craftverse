# Craftverse 官方基础 Mod

[清单](manifest.json) 的包 ID 为 `craftverse`。目标是让官方内容与第三方 Mod 使用同一套公开接口。[工坊](data/workshop.json) 与方块、世界配方共用包加载器。原 [初始物资](starter.json)、[合成](recipes.json) 和[砖窑](kiln.json) 只供旧档比对。[开局配置](game.json)、[界面](ui.json)与包内翻译按[根包契约](../../mod_sdk/game.md)挂载。

[工坊草案](../../mod_sdk/workshop.md) 按世界登记物品、放置状态、标签、合成、加工、工作站与开局配置。运行 `cargo test --locked -p craftverse-content --test blocks` 和 `pnpm test:replay` 对照官方、海岸单独运行、依赖双方的附加包与失败回滚。默认根包声明 `craftverse:start:starter`，安装和选择外部包尚未开放。

## 方块目录

默认世界只加载所选基础包。SDK 的注册样例与独立测试玩法不扩充官方方块目录。开发时用现有方块验证交互，将需要额外包的测试放在独立配置中。旧方块的稳定 ID 按原包锁恢复，显示名和材质文件名不决定存档映射。

`official_package` 将 `data/blocks/` 下的方块定义与世界配方交给同一包加载器。每个文件的字段约束见 [SDK](../../mod_sdk/README.md#方块定义与静态检查)。运行 `python3 mod_sdk/validate.py game/content` 校验官方方块，再运行 `cargo test --locked -p craftverse-content --test blocks` 对照内嵌包与独立海盐砖的状态和回滚行为。新世界通过群系绑定生成方块，迁移前的行为见[兼容基线](../../docs/content-compatibility.md)。

## 生存、装置与角色模式

新建生存世界，种子 8522 对应橡木，785 对应云杉。保持初始视角，按 W 直走到树前，松开后长按左键采下一格原木。靠近拾取，按 E 把原木放进任一合成格，取出 4 块同树种木板。每格摆 1 块木板就能做出工作台，也可以混用树种。选中工作台对树桩上表面按右键放置。右键或按 R 查看工作台，按 E 或 Escape 关闭。当前设备面板只读，工作台可拆回，3×3 配方结算尚未开放。

木材、木板和工作台以[世界掉落物](../../mod_sdk/survival.md#采集)回收。背包满时可以先离开，腾出空间后再靠近。用 `cargo test --locked -p craftverse-session --lib wood_` 复验 9 个树种、混合用料、附加包和独立根包的采收与保存。用 `pnpm test:packages` 复验两条出生点路线。

[世界模拟与权限契约](../../mod_sdk/simulation.md) 说明 game.json 的声明方式和加载限制。可在本地创建种子 42 的创造世界，按 E 搜索装置并逐块放置。

- 把石头按钮、两段红石线、橡木门在平地上排成直线，给门上方留一格。右键或 R 按按钮，收到 13 级信号的门会打开。90 步后电源关闭。门内有人时推迟关闭。
- 箱子与熔炉放置时正面朝向玩家。普通右键使用，潜行持方块时沿命中面放置。设备面板读取当前库存和进度，已取消这两种设备的 R 旋转及 U/O 存取。漏斗仍按电路规则输送。详见[使用契约](../../mod_sdk/simulation.md#按准星使用方块)。
- 生存中在泥土上播种小麦，近水或降雨且有日光和空间时生长。选中小麦，瞄准食草动物按 H 驯养，G 繁殖。选中两块石头按 T 交易。V 近战，B 投掷石头。选中小麦，瞄准空旷草地按 J 发起守卫挑战。产物通过背包的附近掉落物拾取。
- 按 Escape 暂停后切换角色模式。冒险限制挖放。旁观可飞行，暂停单机模拟。极限生存仅限生存角色，确认后锁定，死亡后无法复活。角色模式不改变世界创建时选择的基础模式。

## 内建方块材质

官方基础资源包的根目录是 `game/content/resources/default/`。[包元数据](resources/default/pack.mcmeta) 和 [ID 映射](resources/default/sources.json) 随仓库维护。参照 [Java 版资源包结构](https://zh.minecraft.wiki/w/资源包)，以 `assets/craftverse/` 为命名空间目录，按以下步骤准备本机预览。

1. 将自己提供的本地源包解压到 `game/content/resources/.mc/`，确认存在 `.mc/assets/minecraft/textures/`。当前映射以 Java 版 26.4.1 为准。
2. 在仓库根目录运行 `pnpm resources`，按映射生成 `blockstates/`、`models/block/`、`items/`、`models/item/`、`textures/block/`、`textures/item/`、`textures/gui/sprites/` 和 `textures/environment/`。脚本只复制引用到的 PNG 及其同名 `.mcmeta`，逐文件核对 SHA-256。源包只读。
3. `pnpm dev` 和 `pnpm preview` 首次启动时可自动生成缺失的基础包，以后直接读取 `default/`。使用 localhost 或 127.0.0.1 访问。修改映射后执行 `pnpm resources` 再重启服务，这会覆盖映射指定的目标文件。设置 `CV_LOCAL_PACK=0` 可验证无本地材质的行为。运行 `pnpm build` 后可用 `CV_TEST_LOCAL_PACK=1 pnpm exec playwright test --workers=1` 单独测试本地资源，关闭截图与追踪。

当前方块目录对应 Java 版主表的 1,311 个 ID，未合并基岩版附表。创造目录按放置物品列出，空气、流体状态和部分依附方块没有独立物品。楼梯转角、台阶拼合和栅栏连接见[组合方块模型](../../mod_sdk/README.md#组合方块模型)。部分装饰和机关使用简化形状。注册条目不代表已实现全部状态、开关逻辑和生存掉落。

方块映射可以写单个纹理名或按侧面、顶面、底面排列的数组。例如 `craftverse:block:stone` 使用 `stone.png`，在包内命名为 `block/stone.png`。箱子通过模型的 `craftverse_uv` 字段在显示时取实体图集的对应区域。模型由包内方块定义决定，侧、顶、底三面按每面 16 × 16 像素采样，动画条只显示第一帧，最多绑定 1365 组。空气类条目使用空映射。暂未实现完整 Java 版模型、群系染色或玩家安装资源包。

物品优先使用独立图标，其余引用放置方块的模型。[创造分类](ui/creative.json) 按可放置物品 ID 排列，全部和搜索页直接读取当前宿主的目录。草顶、树叶和水的固定颜色由映射中的 `tints` 在预览时应用，PNG 字节不变。GUI 映射包括创造面板、分类标签、滚动条、菜单按钮、物品槽、快捷栏、选中框、准星与状态图标。映射不改玩法 ID、物品目录和存档。

本机天空使用 `environment/celestial` 中的太阳和八个月相，以及 `environment/clouds.png`。日月随世界时间变化，云层使用世界坐标，穿过 Y=1976 后可以从上方俯看。没有本地包时保留天空渐变与日夜色调，不生成替代贴图。

### 视听资源来源

- `.mc/` 和生成的 `default/assets/` 仅用于本机开发预览，不提交、不写入测试快照、不随发布和离线构建分发。缺少本地包时使用模组定义的方块颜色与客户端基础界面。
- 菜单水车谷背景由 OpenAI 图像工具为项目生成。
- 脚步、放置、风声使用合成噪声，无录音或音乐采样。

## 世界模板与群系

[官方配方](world.json) 通过与外部数据包相同的 `Catalog::freeze` 接口注册。配方 v1 和地形生成器 v12 使用不同的版本号。以下命令在仓库根目录运行，只依赖仓库内的公开文件。

```sh
cargo test --locked -p craftverse-content
cargo run --locked --release -q -p craftverse-content --example atlas
pnpm test:replay
```

[固定样本](tests/fixtures/atlas.json) 每行记录实例 ID、群系 ID、XYZ 和可选地貌变体。种子 42 的标准模板有 73 种自然群系。另测 21 个地貌变体和 1 个空白预设。地貌变体取中心及 XZ 两轴各偏移 96 米的五处地表高差，低于 20 米为平地，20–54 米为丘陵，55 米起为崎岖地形。回放脚本对照原生与 Node WASM 的坐标、环境参数、群系和材料。

运行 `cargo test -p craftverse-session atlas_witnesses -- --nocapture`，在上表每个自然坐标生成实际区块。回放逐项核对表层或洞底衬层，并在邻近相同群系内核对声明的植被和矿物，打印坐标、环境值和方块 ID。空白预设单测。使用 `cargo test -p craftverse-session cave_band` 复核深层挖掘、跨高度加载与重开。

现有地貌以方块颜色、材质、植被和采集掉落区分。地表按群系生成树冠、树干和成片的花草蕨类，沿海、荒漠和高山分别使用耐湿、耐旱和耐寒植物，新地质材料按采集表回收成现有建材。冰盖是固体，熔岩是发光的静态流体，尚未模拟流动或热伤害。地表下方至少 24 格随地表加载，深层按角色高度上下各 24 格加载，编辑另外保留。主世界在 Terrain 维度启用 wild，按种子决定山脊、支峰、裂谷、内海、洞室和地下水道。地下水按水位生成，不模拟水文循环。

地貌版本 2 用主脊、鞍部、分叉山肩与宽谷控制高山形态。干旱带有缓坡迎风面和较陡背面的沙丘，台地与峡谷露出按世界高度排列的陶瓦层。外海会形成有潮口的浅潟湖、高环岛和菌岛。海床按水深和海面温度生成沙地、海草、海带林与珊瑚。水下植物保留水下呼吸判定。陆地林相使用 18 组树木、72 种树形，另有竹林和巨型蘑菇。树冠、枝条和岩层都使用已注册方块。

在种子 2027 的标准世界中，可以从 (10562, 227, -8432) 向东看台地，从 (35076, 1150, 11700) 向北看环礁，从 (29240, -12, -3152) 向东看暖海珊瑚，从 (29624, -10, -1184) 向东看海带林。负 Y 坐标在水下，建议使用创造模式。

在种子 42 的新世界里，可以从 (9558, 132, 21455) 沿河谷俯看弯道，从 (3410, 75, -10695) 查看草原、河滩与林缘，从 (19935, 165, 4796) 查看干支流交汇。草原通过 [树丛配置](../../mod_sdk/game.md) 降低树木生成密度，近景和远景共用树木位置。启用 `wild` 的生成器清单记录 `circulation: 1`、`valleys: 1` 和 `regions: 2`。缺少这些标记或地貌版本不匹配的旧开发档会拒绝加载，请新建世界体验新版地形。

## 从模板创建独立世界

```rust
use craftverse_engine::terrain::{Generator, dimensions::Realm};
use craftverse_engine::coords::Block;

let catalog = craftverse_content::catalog();
let id = "local:save:demo".to_string().try_into().unwrap();
let realm = Realm::new(id, &catalog, "craftverse:template:standard", Generator::new(42)).unwrap();
let home = realm.get("craftverse:world:overworld").unwrap();
let floor = home.surface(36000, 0).unwrap();
assert_eq!(floor.at, Block([36000, -620, 0]));
let water = home.sample(Block([36000, -1, 0])).unwrap();
assert_ne!(floor.biome.unwrap().id, water.biome.unwrap().id);
```

| 实例                         | 算法    | 垂直范围      | 采样语义                                            |
| ---------------------------- | ------- | ------------- | --------------------------------------------------- |
| `craftverse:world:overworld` | Terrain | [-1024, 3072) | 地表或海床，水体和洞穴按 XYZ 查询                   |
| `craftverse:world:nether`    | Cavern  | [-512, 1536)  | 多层洞天，上下基岩，熔岩面 Y=0                      |
| `craftverse:world:end`       | Islands | [-512, 512)   | 原点主岛地表 Y=0，外岛高低错落                      |
| `craftverse:world:canvas`    | Empty   | [-256, 1024)  | 仅属于 `craftverse:template:blank` 模板，无自动落点 |

每份存档由宿主分配唯一 ID。世界 ID 在模板内唯一，包内模板通过 world 实例引用 dimension 配方。同一模板可以声明多个同类型实例。实例的 `salt` 与基础种子异或，0 保留原始种子。用 `scope()` 获取世界及实例 ID，按此隔离区块、编辑和缓存。保存 `recipe()` 的完整 JSON，在加载区块前调用 `verify()` 检查作用域、生成参数和目录快照。版本或依赖不匹配时停止加载，保留原数据。当前仅测试内存区块和配方回放。

## 规则与扩展

宿主提供受信任的包命名空间和 JSON，整批冻结后才能创建世界。类型可以复用引擎提供的算法。群系按 `targets` 注入指定维度，也可由维度的 `biomes` 引用。匹配栖息环境与闭区间后，先取最高优先级，再按稳定 ID 顺序和正权重抽样。温度使用十分之一摄氏度，湿度和区域变化指数取 0–1000。水域深度为整柱水深，洞穴深度从地面向下计算。

[注册测试](tests/catalog.rs) 包含外部维度、权重、乱序注册和多实例示例。当前为引擎数据接口。植被和资源字段只传递配方标识。浏览器装包、角色传送、动态流体和实机渲染尚待接入。

## 通过包清单注册世界

宿主把 `official_package(digest)` 和第三方包放入同一候选库，通过 `packs::Active::activate` 指定根包。纯数据 Mod 的 `data/worldgen.json` 使用上面的配方格式。指向其他包的群系、注入目标或维度类型必须在 manifest.json 中直接声明依赖，即使对方已经启用。配方里可选的 requires 也要在清单中声明。任何定义失败都会保留之前的启用集合、资源和目录。

- [Sage](tests/fixtures/packs/sage/data/worldgen.json) 和 [Amber](tests/fixtures/packs/amber/data/worldgen.json) 同时向主世界 Land 注入群系。前者还注册新的高地维度类型。
- [Trail 清单](tests/fixtures/packs/trail/manifest.json) 引用官方内容和 Sage。[模板](tests/fixtures/packs/trail/data/worldgen.json) 的 start 选择起始实例，spawn 可选，按 XYZ 指定脚部格。注册时检查脚部及上方一格在维度边界内。用 `Realm::start()` 取得实例及可选位置，宿主仍需按实际种子、区块和角色碰撞箱检查落点。
- `cargo test --locked -p craftverse-content --test packs` 复验注册、回滚和存档摘要。运行 `pnpm test:replay` 比较两种包顺序下的锁定清单、起始位置和 122 个陆地采样结果。示例使用测试摘要，没有下载或安装文件。

## 可玩群系

种子 42 的地表样本包括沙丘 (-12030, -8470)、草原 (-12000, -1188)、林地 (-2790, -386) 和雪原 (-11816, 21560)。运行 `cargo test -p craftverse-session ecology` 在样本周边两区块内核对实际生成的地表、植被和地下资源。独立组合 [dune](../../mod_sdk/examples/dune/data/worldgen.json) 向 shoal 注入风纹滩，正反加载顺序由 `pnpm test:packages` 回放。P08 和 P09 原始包按摘要保存在 history 中。

种子 42 的自然地貌样本（X、Y、Z）包括内海海床 (-2242, -5, -1218)、朝正 X 进入的天然洞口 (-2151, 9, -1397)、地下水面 (-2052, -21, -1004) 和向正 X 陡降的崖顶 (-1410, 45, -374)。

默认世界没有群系绑定人造结构。测试用配方显式绑定 `craftverse:structure:vault`，用于验证跨区块楼梯、开采、重载和远景一致性。独立玩法 dune 在风纹砂塔旁生成可用潮凿开采的盐壳。

苍白林以苍白苔藓块为地表，盐沙丘使用砂岩。温带林地、湿林和针叶林分别使用草方块、苔藓或灰化土。林地的树根要求与地表绑定保持一致。地表冰雪要求当地气温不高于 0°C，陡坡可以露岩。低温平原也会出现积雪。运行 `cargo test --release -p craftverse-content snow_and_ice -- --nocapture` 检查三个种子。

### 下界自然群系

`craftverse:world:nether` 在 Y=0 附近生成有岩棚覆盖的熔岩海，向上延伸出多层空腔。不同的温度、湿度目标和偏移决定群系。官方配方在 [world.json](world.json)，可玩装饰在 [game.json](game.json)。每层按露出地面、洞顶位置和净空生成。上方与下方的基岩封层始终保留。当前洞穴地形版本为 4。

| 群系名             | 代表性地形和植被                               |
| ------------------ | ---------------------------------------------- |
| `nether_wastes`    | 下界岩、沿岸沙砾与岩浆块、熔岩瀑               |
| `crimson_forest`   | 绯红菌岩、巨型绯红菌、菌光体与垂泪藤           |
| `warped_forest`    | 诡异菌岩、巨型诡异菌、下界苗与缠怨藤           |
| `soul_sand_valley` | 灵魂沙、灵魂土、蓝色灵魂火与支撑洞顶的玄武岩柱 |
| `basalt_deltas`    | 玄武岩和黑石交错的矮柱、熔岩洼地与岩浆块       |

巨型绯红菌通常高 8–14 格，少数可到 25 格，垂泪藤从菌盖向下生长。巨型诡异菌通常高 9–15 格，少数可到 27 格，缠怨藤从地面向上生长。两者都有单柄和带侧柄的变体，菌盖边缘分段下垂，内部嵌有菌光体。地面和洞顶共用 6 × 6 的候选网格，洞顶荧石已按网格面积调整尝试频率。

下界将参考高度按 `Y = (参考层 − 32) × 16` 换算，在 2048 格的范围内保留小矿簇。每种矿的高度曲线独立，簇的尺寸上限只限制一次尝试，邻近矿簇可能连成更大的一片。

| 矿物         | Y 范围       | 每簇上限 | 生成位置                   |
| ------------ | ------------ | -------- | -------------------------- |
| 下界石英矿石 | −352 至 1360 | 14       | 下界岩，可在洞壁和地面出露 |
| 下界金矿石   | −352 至 1360 | 10       | 下界岩，可在洞壁和地面出露 |
| 远古残骸     | −384 至 −128 | 3        | 主矿带，在 −256 附近最丰富 |
| 远古残骸     | −384 至 1392 | 2        | 稀疏分布，叠加在主矿带上   |

玄武岩三角洲的玄武岩和黑石外壳下保留部分下界岩，石英和金矿在该群系中的尝试率翻倍。远古残骸可替换下界岩、玄武岩或黑石，六个面均需避开天然空气。三种矿物目前用 2 级矿镐采集，掉落各自的原块。

用 `cargo test --release -p craftverse-content --test deposits -- --nocapture` 对比跨区块采样、母岩、富集层和埋藏条件。用 `cargo test --release -p craftverse-session nether_ores` 复验挖掘、掉落和重载。矿脉配置和独立包示例见 [Mod 开发指南](../../mod_sdk/game.md)。

用 `cargo test --release -p craftverse-content --test vaults` 复验跨种子地质、上下封层与熔岩落点。用 `cargo test --release -p craftverse-session window::relief` 复验[独立包](../../mod_sdk/cavern.md)的跨区块菌盖、挖掘和重载。固定坐标来自[种子 42 的采样](tests/fixtures/atlas.json)。

### 高度和矿脉

主世界共 4096 层，范围 [-1024, 3072)，海平面 Y=0。海平面以下占 1024 层，海平面及以上占 3072 层。山体在 Y=400 以上放大高差 45%，自然地表最高 Y=2576。种子 42 在 (16843, 5046) 的峰顶为 Y=2531。云层位置由根包 `climate.cloud_y` 指定。

下表为 [主世界配置](world.json) 中的富集高度，生成率在节点间插值。各矿物使用独立的空间采样，遇到洞穴空气时可降低出现率。Y=-512 及以下替换为深层基岩及对应的深层矿石。生物群系的 `paint.ore` 仍负责浅层零散材料，与矿脉分开。

| 矿物   | 主要富集高度 Y | 分布                      |
| ------ | -------------: | ------------------------- |
| 煤     |            340 | 低山到高山                |
| 铜     |           -115 | 海平面附近及浅层          |
| 铁     |     -380、1640 | 地下与高山两个峰值        |
| 青金石 |           -510 | 深层岩石交界              |
| 金     |           -645 | 中深层                    |
| 红石   |     -1024 附近 | 越深越密集                |
| 钻石   |     -1024 附近 | 偏深层且较少裸露          |
| 绿宝石 |           1820 | 仅地表海拔至少 720 的山地 |

运行 `cargo test --release -p craftverse-session mineral_lenses` 检查实块和跨区块生成。以上为生成分布，未规定采集工具和掉落配方。

### 村址测量

运行 `cargo run --release -p craftverse-content --example survey`。在种子 42 的 (-2040,-1016) 周围试放，方窗左上角为局部坐标原点。输出 16 米网格中未进入最大可建区的地块索引、以米为单位的公共用地与宅地起点、去重道路长度和按中位高度平整的挖填总体积。所有试放都在副本中进行。

测量工具只在原地估算村址。它在最大的四邻接陆地区域内试放一块 64 米见方的公共用地和 12 块 24 米见方的宅地，按中位高度估算挖填量。道路是避开水面与宅地的平面草图，未验证角色能直接步行通过。工具不限制地块高差、单步坡度或可建面积比例，布局结果不影响出生位置或世界生成。

以下为引入区域风场之前的历史勘测数据。新版生成器会改变同一种子的落点和生态分布，旧版野外开发存档需要新建世界。

运行 `node scripts/survey.mjs` 可复测种子 0–99 的默认出生点，逐种子记录保存在 `dist/survey/spawn.jsonl`。生态探索单独沿 12 条四邻接路线寻找草甸、干草原和森林的气候核心。按 60 Hz 的角色步行与跳跃能力估算可达性，未模拟树木、建筑或玩家停顿。90 个种子找到全部三类核心，96 个种子找到异区，首个异区的中位时间为 38.02 秒。

运行 `node scripts/survey.mjs wild` 复测荒野路线。0–99 号每个种子用独立抽样流选 10 个距离出生点至少 8192 米、海拔低于 400 米的普通内陆点，按与出生点相同的四邻接规则计时。先选点再寻路。以最近秩统计 1000 个结果，未找到路线按无穷大排在末尾。P46、P50、P86、P90 分别为 44.98、46.53、89.82、141.43 秒。92 个样本在给定路线和时间预算内未找到异区，保留在 `dist/survey/wild.jsonl`。
