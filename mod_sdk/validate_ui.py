"""Standalone static UI 1 checks. Output is a single machine-readable record."""
import json
import re
import sys
from pathlib import Path

from jsonschema import Draft202012Validator

SCHEMAS = Path(__file__).resolve().parent / "schemas"


def check(condition, code):
    if not condition:
        raise ValueError(code)


def read(path, limit=65536):
    with path.open("rb") as stream:
        data = stream.read(limit + 1)
    check(len(data) <= limit, "size")
    return json.loads(data.decode("utf-8"))


def checked(path, name, limit):
    value = read(path, limit)
    schema = read(SCHEMAS / (name + ".schema.json"))
    error = next(Draft202012Validator(schema).iter_errors(value), None)
    if error:
        raise ValueError(f"{name}:{error.json_path}")
    return value


def validate(root):
    manifest = checked(root / "manifest.json", "manifest", 65536)
    owner = manifest["id"]
    if manifest["type"] == "resource":
        checked(root / "ui/theme.json", "theme", 4096)
        return owner
    check(manifest["type"] == "mod", "type")
    ui = checked(root / "ui/panels.json", "ui", 32768)
    check("id" not in ui or ui["id"].split(":")[0] == owner, "namespace")
    panels = ui["panels"]
    locales = [read(root / "localization" / (tag + ".json")) for tag in ("zh-CN", "en-US")]
    for labels in locales:
        check(isinstance(labels, dict) and len(labels) <= 128, "labels")
        for key, text in labels.items():
            check(re.fullmatch("[a-z][a-z0-9_]{0,47}", key), "key")
            check(isinstance(text, str) and text.strip() and len(text.encode("utf-16-le")) <= 512, "text")
    check(locales[1].keys() <= locales[0].keys(), "languages")
    # Host-supplied UI 1 labels are not package strings or authority grants.
    supplied = {"inventory": {"backpack", "chest", "grid", "product", "recipes"},
                "container": {"firing", "output"}}
    if (root / "ui/theme.json").exists():
        checked(root / "ui/theme.json", "theme", 4096)
    seen = set()
    replaced = set()
    for panel in panels:
        name = panel["id"]
        check(name.split(":")[0] == owner and name not in seen, "namespace")
        seen.add(name)
        available = locales[0].keys() | supplied.get(panel["target"], set())
        check(panel["title"] in available, "title")
        target = panel["target"]
        slots = []
        for node in panel["children"]:
            if "label" in node:
                check(node["label"] in available, "label")
            if node["type"] == "button":
                check(target != "hud", "hud")
            if node["type"] == "slots":
                check(target in ("inventory", "container") and node["bind"] not in slots, "slots")
                slots.append(node["bind"])
        if "replace" in panel:
            check(panel["replace"] not in replaced and target == "inventory" and slots == ["backpack"], "replace")
            replaced.add(panel["replace"])
    return owner


if __name__ == "__main__":
    try:
        check(len(sys.argv) == 2, "path")
        package = validate(Path(sys.argv[1]))
    except (OSError, UnicodeError, json.JSONDecodeError, RecursionError):
        print(json.dumps({"ok": False, "code": "read"}))
        sys.exit(1)
    except ValueError as error:
        print(json.dumps({"ok": False, "code": str(error)}))
        sys.exit(1)
    print(json.dumps({"ok": True, "id": package}))
