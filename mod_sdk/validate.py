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
    if "fallDelay" in definition and type(definition["fallDelay"]) is not int:
        raise ValueError("fallDelay")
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
    model = definition["model"]
    if (model == "elements") != ("elements" in definition):
        raise ValueError("modelElements")
    for part in definition.get("elements", []):
        if any(type(x) is not int for x in part) or any(part[i] >= part[i+3] for i in range(3)):
            raise ValueError("modelBounds")
    axes = {}
    if model == "slab":
        axes["type"] = ["bottom", "top", "double"]
    if model == "stairs":
        axes["half"] = ["bottom", "top"]
    if model in ("door", "signal_door"):
        if (definition["collision"] != "full" or len(initial) != 5
                or initial.get("half") != "lower"
                or any(initial.get(k) != "false" for k in ("open", "powered"))):
            raise ValueError("doorInitial")
        axes["half"] = ["lower", "upper"]
        axes["hinge"] = ["left", "right"]
        axes["open"] = axes["powered"] = ["false", "true"]
    if model in ("stairs", "gate", "door", "signal_door") or (model == "elements" and "facing" in initial):
        axes["facing"] = ["north", "east", "south", "west"]
    if model == "gate" and ("open" in initial or "powered" in initial):
        if definition["collision"] != "full" or any(
            initial.get(key) != "false" for key in ("open", "powered")
        ):
            raise ValueError("gateInitial")
        axes["open"] = axes["powered"] = ["false", "true"]
    for state in seen:
        props = dict(state)
        for key, values in axes.items():
            if props.get(key) not in values or any(
                tuple(sorted({**props, key: v}.items())) not in seen for v in values
            ):
                raise ValueError("modelStates")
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
        definitions = {}
        for path in blocks:
            block = read(path)
            check_block(block, f"{pack['id']}:block:{path.stem}")
            definitions[block["id"]] = block.get("definition", {})
            group = block.get("definition", {}).get("fenceGroup")
            if group:
                owner = group.split(":")[0]
                if owner != pack["id"] and owner not in pack.get("dependencies", {}):
                    raise ValueError("fenceGroupDependency")
        walls = set()
        for key, definition in definitions.items():
            if "wallVariant" not in definition:
                continue
            path = root / "data/blocks" / (key.split(":")[-1] + ".json")
            wall = definition["wallVariant"]
            target = definitions.get(wall, {})
            if (wall in walls or target.get("model") != "elements" or
                    target.get("collision") != "empty" or
                    set(target["initial"]) != {"facing"}):
                raise ValueError("wallVariant")
            walls.add(wall)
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
