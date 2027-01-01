# 官方玩法与存档开发记录

首次正式 Release 前，开发构建无需兼容旧存档。更新内容、生成器或存档格式时，使用新世界验证交互、保存、退出和重开。下面的原型映射与旧档样本是历史实验记录。作者可用的接口见 [Mod SDK](../mod_sdk/README.md)。下列旧数字、文件布局和内部类型仅用于识别原型数据。

当前构建使用 [三段式内容 ID](../mod_sdk/README.md#内容-id)。标准模板 `craftverse:template:standard` 下的世界 ID 为 `craftverse:world:overworld`、`craftverse:world:nether` 和 `craftverse:world:end`。以下两段式名称仅描述历史样本。新建世界后才能验证新包和依赖锁，不要直接改写旧存档中的字符串。

## 原型内容清单

- 清单 1 的官方包为 `craftverse` 0.1.0。原型地表日志用短名称，玩家记录中的 `slots` 是九个方块编号，`selected` 是从零开始的槽位位置。只有识别为该旧版的记录才能使用下表。
- [世界配方](../game/content/world.json) 格式 1 与地形生成器版本 12 分别锁定。标准模板 `craftverse:standard` 从实例 `craftverse:home` 开始，另有 `below` 和 `beyond`，依次对应 `surface`、`depths` 和 `frontier` 维度。空白模板 `craftverse:blank` 的 `canvas` 实例引用 `empty`。这里省略的前缀均为 `craftverse:`。旧地表文件的 `surface/` 是记录前缀，不能据此推断任意世界的起始实例。

| 旧编号 | 0     | 1    | 2    | 3    | 4    | 5     | 6      | 7     | 8    | 9     | 10    |
| ------ | ----- | ---- | ---- | ---- | ---- | ----- | ------ | ----- | ---- | ----- | ----- |
| 短名   | grass | rock | soil | sand | snow | cedar | leaves | brick | lamp | slate | water |

恢复时使用完整命名空间。编号 10 仅用于地形，不是可选快捷栏方块。原型放置状态使用 `facing` 和 `brightness`。灯亮度 15，其余放置方块为 0。未知名称、非法朝向、错误亮度和越界位置都不能静默替换为空气。

| 内容                                                   | 已有标识和约束                                                                                                                                                                           |
| ------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [初始物资](../game/content/starter.json)               | `craftverse:` 下的 `cedar`、`rock`、`soil`、`leaves`、两把不同耐久的 `pick`、`resin`。另有 `plank`、`grass`、`lamp`、`jar` 和 `brick` 参与产出。                                         |
| [合成](../game/content/recipes.json)                   | `craftverse:wood` 包含雪松木和木板。旧配方没有独立 ID，不能把数组下标延续为新 ID。按配方分别复验木板、石镐、草方块和灯，最后一项还返还空罐。                                             |
| [加工](../game/content/kiln.json)                      | `workshop.kiln` 是旧玩家数据字段。泥土加雪松木或木板，180 步产一块红砖。材料和燃料在产出时一起扣除。设备和加工配方尚无独立 ID。                                                          |
| [UI 1 固定样本](../tests/fixtures/workshop-ui-v1.json) | 四个面板为 `craftverse:backpack`、`craftverse:chest`、`craftverse:grid`、`craftverse:kiln`。列数依次为 6、6、2、2。操作为 `craft`、`recipes` 和 `collect`。面板 ID 不代表设备或物品 ID。 |

## 冻结的浏览器旧档

[workshop-v12.cvworld](../tests/fixtures/workshop-v12.cvworld) 来自提交 `3399679` 的 Chromium 测试配置，未启用角色。文件为 CVWORLD/1 原世界迁移，内部世界清单版本 2，无包锁。后续测试直接读取原始导出字节，不要用新版写入器重新生成。此样本仅覆盖可玩地表和本地角色，多维度归档另由 OPFS 联测覆盖。

1. 创建名为 Workshop v12 的创造世界，种子 42。在出生点选第 9 格放灯。将第 8 格改为石板并保持选中。旧槽位数组为 `[0,1,2,3,4,5,6,9,8]`，选中位置为 7。灯在 `[-2037,100,-1016]`，朝上，亮度 15。
2. 把耐久 42 的石镐移入个人箱，保留耐久 16 的石镐。用一份雪松木合成四块木板，砖窑放入八份泥土和一份雪松木。暂停、保存并选择导出原世界。样本在第 24 步暂停，重新录制时进度可能不同。
3. 迁移到空浏览器配置，刷新后核对选中格、视线目标、工具和加工进度。再走 155 步仍无产出，下一步扣一份泥土和燃料。只能领取一块红砖。再次导出到另一来源，重进仍有红砖，砖窑不能重复领取。
4. 同种子检查桥面与桥下空间、拱门、灯塔和树冠。损坏文件、未知方块和非法进度须被拒绝，不能污染已有状态。

需要回看历史迁移实验时，可在仓库根目录单独运行以下命令。这些实验不再作为正式发布前的包回归条件。

```sh
cargo test --locked -p craftverse-session legacy
pnpm --filter @craftverse/client exec vitest run src/ui/legacy.test.ts
pnpm build
pnpm exec playwright test tests/opfs.spec.js -g "v12|cvworld crosses"
```

## 两套受信玩法的回归

在根目录安装固定工具链、依赖和 Playwright Chromium 后运行 `pnpm test:packages`。命令使用[受信测试配置](../tests/fixtures/games.json)构建一次，比较无窗口与 WASM 回放，在浏览器中执行[玩法测试](../tests/packages.spec.js)，再新建世界核对物品操作、退出重开和缺包时的写入保护。包锁、构建版本、提交、离线清单 ID 与拒绝样例记录在 `dist/packages/replay.json`。默认发布构建不选择测试配置。

- [附加包](../tests/fixtures/packs/bay/manifest.json)用官方岩石和泥土制作潮光砖。正反序配置产生相同包锁。测试验证放置、显示颜色、碰撞、背包和状态，缺依赖的包无法开局，已有世界仍能重开。
- [独立根包](../tests/fixtures/packs/salt-coast/game.json)只加载 coast。模板、出生坐标、地层、物品、压盐机、面板、语言与主题由根包提供。验证制造、加工、放置、退出重载和切回默认世界。移除模板、伪造权限或引用未声明的官方物品时拒绝。
- [生存回放](../mod_sdk/survival.md)覆盖 shoal 独立开局时的采集、工具磨损与无饥饿规则，以及 mist 扩展效果的加载顺序和驱散。[浏览器测试](../tests/survival.spec.js)从空手开始验证制作、进食、建造和重载。
- `cargo test --locked -p craftverse-session package_order_changes` 在真实交互后交换包输入顺序，断言运行时编号改变、日志和射线目标保持一致。静态边界检查允许测试夹具、版本化旧档读取和构建打包，阻止正式依赖树引入官方内容、UI 依包名授权和已移除的临时实现回流。

在安装了 Edge 的机器上运行 `CV_EDGE=1 CV_OFFLINE=1 pnpm test:packages` 可复验离线玩法。包测试先缓存构建，再断开浏览器网络，验证独立角色的维度、背包与模式重开。需要精确控制时间的场景通过[浏览器回放](../tests/offline-shoal.js)另开一个正式 WASM 会话，检查作物、生物、战斗、信号和运输。脚本信号授权目前只在原生宿主验收。受信测试配置不提供玩家安装入口。

`pnpm test:multiplayer` 复验同一受信包在房主和独立服中的权威结果，包括容器争用、机器进度、战斗、跨端恢复和重试。独立根包 coast 还会与单机回放对照。测试需要本机 Chromium 和 Edge。

## 锁定后的地表与玩家记录

首次正式发布前不承诺开发版本之间的存档兼容。内容或格式变更后请使用新建测试世界，验证当前构建的保存与重开。已有[样本摘要](../tests/fixtures/save-packs.json)只记录历史实验，不要求后续开发构建追加。

首次成功保存时写入包锁和格式 2 配方，包含初始规则、模板、实例和生成器清单。包锁记录宿主选定的 ID、版本、来源和内容摘要。重开、导入和导出都在本机受信配置中匹配完整包锁与配方。导入文件不提供代码、目录或权限。找不到匹配时保留原文件。

地表键继续使用 `surface/x/z`，值为实例 ID 与按坐标排序的编辑列表。放置记录包含完整方块 ID 和属性，挖空为 null。快捷栏保存九个带命名空间的物品 ID，selected 仍是槽位位置。只有无锁且生成器匹配的旧世界进入 v12 读取器。全部玩家和区块验证后，下一次保存用同一批提交迁移，旧记录保留在历史版本。分享不含玩家记录。

v12 角色没有生命状态。迁移时按 [P08 归档工坊](../game/content/history/p08/data/workshop.json)读取并锁定原规则，保留背包、装备耐久和加工进度。生存兼容测试仅在内存中改写旧样本的模式与封装校验值，保留玩家和区块原始字节。新建的生存世界使用当前包，重开时必须提供包声明的生命状态，不能通过删除该字段重置角色。
