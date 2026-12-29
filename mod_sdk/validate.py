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
