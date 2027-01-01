# 洞穴群系植被

可玩根包在 `game.json` 顶层配置可选数组 `cavernFeatures`。规则只应用于 `Cavern` 维度，省略时不生成。每项对应一个群系，最多 64 项。宿主根据世界种子和绝对坐标选择每层洞底与洞顶的生长点。

下面的片段用于 shoal（主仓库 `tests/fixtures/packs/shoal/game.json`） 测试。先声明使用 `Cavern` 算法的维度，把它加入 `shoal:biome:flats` 的 `targets`，再将维度的 `CavernRock` 映射到 `shoal:block:crust`。

```json
{
  "cavernFeatures": [
    {
      "biome": "shoal:biome:flats",
      "ground": ["shoal:block:crust"],
      "canopy": {
        "stem": "shoal:block:duct",
        "cap": "shoal:block:salt_brick",
        "light": "shoal:block:crate",
        "height": [6, 14, 27],
        "thick": 10,
        "density": 100
      },
      "cover": [["shoal:block:carrots", 9]],
      "ceiling": ["shoal:block:beacon", 6]
    }
  ]
}
```

| 字段 | 规则 |
| --- | --- |
| `biome` | 必填，对应的群系需要使用 `Cavern` 或 `Any` 生境。 |
| `ground` | 必填，1 到 8 个基底方块 ID。地面植被要求出露的地质材料映射到其中一个方块。 |
| `canopy` | 每个 6 × 6 网格内选取一个随机偏移的候选点。每层按 `density` 指定的 1 到 100 整数百分比尝试生长，附近的候选点有机会共享一次疏密抽样，形成林间空地。菌盖半径最多 3 格，边缘受相邻候选点与地形约束。 |
| `canopy.stem`、`canopy.cap`、`canopy.light` | 声明 `canopy` 时必填，依次指定菌柄、菌盖、菌光体方块。 |
| `canopy.height` | 可选，依次为含菌盖的最小高度、常见高度上限和最高高度，默认 `[6, 14, 27]`。三个整数须非递减，范围 6 到 32。约 1/9 的候选点会尝试超过常见高度，净空不足时压低，低于最小高度或主柄受阻时放弃。 |
| `canopy.thick` | 可选，尝试生成十字形粗柄的整数百分比，范围 0 到 100，默认 10。侧柄须落在符合规则的基底上并与主柄相连。 |
| `canopy.hanging`、`climbing` | 两者均为 `[藤身方块, 末端方块]`，分别从菌盖下垂和从地面攀升。 |
| `cover` | 至多 8 项的 `[方块, 分母]` 数组。每列按顺序以 1 / 分母的概率尝试生成地被，选中后停止。 |
| `ceiling` | `[方块, 分母]`。在每个 6 × 6 网格的候选点按洞顶所在群系尝试生成晶簇，成功概率为 1 / 分母，允许悬挂在液面上。 |

分母限 1 至 65535 的整数。缺省的形态不生成，方块取注册的初始状态。每条引用必须属于根包或其声明的依赖。越界、重复群系、找不到的群系或方块、类型不匹配和未知字段都会使宿主拒绝开局。

生长只在生成阶段执行。基底判断使用矿脉和地表涂层生效后的方块。菌盖按同心层向外收低，垂边与坡面之间预留至少三格空气，藤可继续下垂。独立查询相邻区块时会重算边界外的生长点，实际写入局限本区块的空气，保留出生空间。玩家编辑在生成后重放，同一种子重载不会恢复已采走的方块。世界生成采样器仍返回原始地质与群系，植被、地被和玩家修改由可玩会话叠加。

在完整工作区运行 `cargo test --release -p craftverse-session window::relief::cavern_tests` 可复验独立根包开局、跨区块菌盖的采集与重载、失败输入和多层森林。
