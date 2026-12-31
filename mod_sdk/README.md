# Craftverse Mod SDK

**扩展清单 1**。这个目录可独立复制。引擎提供清单读取和实验性 WASM 宿主。游戏内安装、第三方脚本运行和发布工具尚未开放。

## 官方与第三方的接口边界

官方基础 Mod 的包 ID 为 `craftverse`。设计目标是让它与其他包使用同一套公开契约，允许独立玩法组合不依赖官方包。当前仍在迁移。内置配方、物资和宿主绑定尚未全部对外开放。下文逐项说明可验证的能力，内置示例在游戏中运行只证明该示例已接入。

## 四类扩展

[清单 Schema](schemas/manifest.schema.json) 和[正反例](examples/manifests.json)共用格式 1。必填字段为 format、type、id、name、version。版本用三段十进制数，每段最多九位，除 0 外不带前导零。可选 license 声明许可，engine 限制引擎 API，dependencies 和 conflicts 分别按包 ID 指定必要依赖和互斥版本。约束允许 `*`、完整版本（可带 `=`）、SemVer 的 `^` 或 `~` 加完整版本。

- `mod` 提供数据和默认资源。纯数据包省略 script。脚本声明必须列出能力和固定入口 scripts/main.wasm，声明不代表授权。
- `resource` 覆盖已有资源。
- `shader` 指定 graph 为 effects.json，只描述受限效果。
- `modpack` 至少声明一个依赖，可提供配置，无执行入口。

下面的制作步骤和 validate.py 专用于带方块的 Mod。其他清单可用支持 Draft 2020-12 的校验器单独检查。

## 用 Codex 开始

在包含本目录的工作区打开 Codex。也可以把本目录单独交给其他编程助手，指定 [AGENTS.md](AGENTS.md) 为入口。下面的任务可以直接使用。

> 阅读 SDK 的 AGENTS.md 和 README.md。以 examples/wind-brick 为模板，在 SDK 根目录下新建 my-mod/，包 ID 用 coast，显示名为海岸工坊，添加一个名为海盐砖的方块 coast:salt_brick。保留原示例，在新目录上运行文档中的静态检查，报告生成的文件和结果。

## 手动制作

从本目录执行 `cp -R examples/wind-brick my-mod`，使用尚不存在的目标目录。修改两份文件。

| 文件 | 示例 | 修改规则 |
| --- | --- | --- |
| [manifest.json](examples/wind-brick/manifest.json) | `workshop` | 设置包 ID、显示名和版本，保留格式版本与类型。见[清单 Schema](schemas/manifest.schema.json) |
| [data/blocks/wind_brick.json](examples/wind-brick/data/blocks/wind_brick.json) | `workshop:wind_brick` | 冒号前与包 ID 一致，冒号后与文件名去掉 .json 后一致。见[方块 Schema](schemas/block.schema.json) |

例如 `coast:salt_brick` 对应 `data/blocks/salt_brick.json`。这个最小示例只定义方块身份和名称。它不包含纹理、发光或信号逻辑。

## 静态检查

发行样本解压后也可在 SDK 根目录执行 `python3 validate.py examples/wind-brick`。

需要 Python 3 和支持 Draft 2020-12 的 jsonschema 4.18+。如未安装，可在虚拟环境中执行 `python3 -m pip install 'jsonschema>=4.18,<5'`。在 SDK 根目录运行以下命令，将第一行的 `examples/wind-brick` 换成 `my-mod` 即可检查自己的副本。

```sh
python3 - examples/wind-brick <<'PY'
import json, sys
from pathlib import Path
from jsonschema import ValidationError, validate

def read(path):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        sys.exit(f"{path}: {error}")

def checked(path, schema):
    data = read(path)
    try:
        validate(data, read(Path("schemas") / schema))
    except ValidationError as error:
        sys.exit(f"{path} {error.json_path}: {error.message}")
    return data

root = Path(sys.argv[1])
manifest = checked(root / "manifest.json", "manifest.schema.json")
blocks = sorted((root / "data/blocks").glob("*.json"))
if not blocks:
    sys.exit("未找到方块定义")
for path in blocks:
    block = checked(path, "block.schema.json")
    expected = f"{manifest['id']}:{path.stem}"
    if block["id"] != expected:
        sys.exit(f"{path} 的方块 ID 应为 {expected}")
print(f"通过静态检查：{manifest['id']}，{len(blocks)} 个方块")
PY
```

原示例应输出 `通过静态检查：workshop，1 个方块`。检查范围仅包含清单、方块字段和 ID 对应关系。它不会执行包内代码，也不能验证游戏效果。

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

这里有两套独立示例。游戏在构建时内置它们。打开「设置」可启用「行囊助手示例」或选择「松林」主题。改动 SDK 副本后只能做静态检查，客户端还没有任意第三方包的安装入口。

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
| `menu` | 主菜单世界列表就绪后 | 说明文字，离开列表时移除 |
| `hud` | 游玩时右上角，随暂停或 F1 隐藏 | `capacity` 读取背包已用格数百分比，禁止按钮和物品格 |
| `inventory` | 随身工坊 | `backpack` 显示原背包的物品格 |
| `container` | 工坊设备区域 | `toggle` 展开或收起示例的 `details` 提示 |

| type | 字段 | 行为 |
| --- | --- | --- |
| `text` | `label` | 显示语言键对应的文字 |
| `icon` | `pixels` | 64 位 0/1 字符串按行绘制 8 × 8 装饰图案，1 使用主题强调色 |
| `progress` | `label`、`bind` | 宿主读取实时数值，显示范围 0 至 100 |
| `slots` | `bind`、`columns` | 按原顺序排列获准访问的物品格，每行 1 至 9 格，交易仍由游戏处理 |
| `button` | `label`、`action` | 请求宿主执行本包在该区域获准的操作，点击时再次检查可用性 |

同一面板不能重复绑定同组格子。默认追加面板。只有宿主另行允许时，`inventory` 面板可以用 `"replace": "craftverse:backpack"` 替换背包布局，且必须保留一组背包格。一个目标同时只接受一个替换，冲突时拒绝后来的整份定义。停用后恢复原布局，物品仍归当前角色。

宿主逐包、逐区域提供数据和操作。文件里写入绑定名不会创建能力。其他包不能自动继承示例权限。这里没有 DOM、脚本、任意 CSS、任意 URL、身份管理、授权对话框或存档操作接口。界面授权独立于 WASM ABI 1。

### 资源包主题

`resource` 包可提供 `ui/theme.json`。只允许 `format` 和非空的 `tokens`，文件上限 4 KiB。颜色用六位十六进制 RGB。背景 `surface` 和格子 `slot` 每个通道取 00 至 4F，强调色 `accent` 每通道取 A0 至 FF，圆角 `radius` 为 0 至 8 的整数像素。按从低到高的优先级逐项覆盖，未声明的值继承前一层。非法主题整层跳过。样式只影响工坊及游玩 HUD，身份和宿主提示使用原样式。
