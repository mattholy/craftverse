"""Static checks for one data Mod. Run from any directory with a package path."""
import json
import os
import sys
from pathlib import Path
from jsonschema import Draft202012Validator, ValidationError

SCHEMAS = Path(__file__).resolve().parent / "schemas"


def unique_keys(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicateKey")
        result[key] = value
    return result


def read(path):
    return json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique_keys)


manifest_schema = Draft202012Validator(read(SCHEMAS / "manifest.schema.json"))
block_schema = Draft202012Validator(read(SCHEMAS / "block.schema.json"))


def check_block(block, expected):
    block_schema.validate(block)
    if block["id"] != expected:
        raise ValueError("namespace")
    if "definition" not in block:
        return
    definition = block["definition"]
    if any(type(c) is not int for c in definition["color"]):
        raise ValueError("color")
    initial = definition["initial"]
    seen = set()
    for row in definition["states"]:
        props = row["properties"]
        if type(row["brightness"]) is not int:
            raise ValueError("brightness")
        if props.keys() != initial.keys():
            raise ValueError("propertyKeys")
        key = tuple(sorted(props.items()))
        if key in seen:
            raise ValueError("duplicateState")
        seen.add(key)
    if tuple(sorted(initial.items())) not in seen:
        raise ValueError("initialState")


def main(root):
    path = root / "manifest.json"
    try:
        pack = read(path)
        manifest_schema.validate(pack)
        if pack["type"] != "mod":
            raise ValueError("type")
        blocks = sorted((root / "data/blocks").glob("*.json"))
        if not blocks:
            raise ValueError("noBlocks")
        for path in blocks:
            check_block(read(path), f"{pack['id']}:{path.stem}")
    except ValidationError as error:
        sys.exit(json.dumps({"ok": False, "code": "schema", "path": str(path), "field": error.json_path}))
    except (OSError, json.JSONDecodeError, UnicodeError):
        sys.exit(json.dumps({"ok": False, "code": "read", "path": str(path)}))
    except ValueError as error:
        sys.exit(json.dumps({"ok": False, "code": str(error), "path": str(path)}))
    lang = next((os.environ[k] for k in ("CV_LANG", "LC_ALL", "LC_MESSAGES", "LANG")
                 if os.environ.get(k)), "")
    if lang.lower().split(".")[0].replace("_", "-").split("-")[0] == "en":
        print(f"Static validation passed for {pack['id']} (blocks checked: {len(blocks)})")
    else:
        print(f"通过静态检查：{pack['id']}，{len(blocks)} 个方块")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit('{"ok": false, "code": "arguments"}')
    main(Path(sys.argv[1]))
