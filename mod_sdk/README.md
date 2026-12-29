# Craftverse Mod SDK

**草案 1 · 纯数据方块示例**。这个目录可独立复制。当前提供格式草案、示例和静态检查步骤。游戏加载器、WASM 绑定与发布工具尚未实现。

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
