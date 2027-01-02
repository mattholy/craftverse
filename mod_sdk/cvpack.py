"""Validate and deterministically package Manifest V1 UI, theme and bloom files."""
import base64
import json
import re
import sys
import tempfile
import zipfile
import zlib
from functools import lru_cache
from pathlib import Path

from jsonschema import Draft202012Validator

SCHEMAS = Path(__file__).resolve().parent / "schemas"
MANIFEST = "manifest.cv.json"
KEY = re.compile("[a-z][a-z0-9_]{0,47}")
LIMIT = 256 * 1024


def check(ok, code):
    if not ok:
        raise ValueError(code)


def unique(pairs):
    obj = dict(pairs)
    check(len(obj) == len(pairs), "duplicateKey")
    return obj


def invalid_number(_):
    raise ValueError("number")


@lru_cache
def schema_spec(name):
    return json.loads((SCHEMAS / (name + ".schema.json")).read_text(encoding="utf-8"))


def document(raw, schema=None, units=None):
    text = raw.decode("utf-8")
    if units is not None:
        check(len(text.encode("utf-16-le")) <= 2 * units, "size")
    obj = json.loads(text, object_pairs_hook=unique, parse_constant=invalid_number)
    if schema:
        error = next(Draft202012Validator(schema_spec(schema)).iter_errors(obj), None)
        if error:
            raise ValueError(f"{schema}:{error.json_path}")
    return obj


def read(root, name, limit):
    # Only read declared files. A legitimate relative name can still cross
    # the project boundary through a symlink to a folder or file.
    path = root
    for part in name.split("/"):
        check(part not in ("", ".", "..") and "\\" not in part, "path")
        path /= part
        check(not path.is_symlink(), "link")
    check(path.is_file() and path.resolve().is_relative_to(root), "path")
    with path.open("rb") as stream:
        raw = stream.read(limit + 1)
    check(0 < len(raw) <= limit, "size")
    return raw


def check_icon(raw):
    check(raw.startswith(b"\x89PNG\r\n\x1a\n"), "icon")
    offset = 8
    data = bytearray()
    while offset + 12 <= len(raw):
        size = int.from_bytes(raw[offset:offset + 4], "big")
        end = offset + 8 + size
        check(end + 4 <= len(raw), "icon")
        kind = raw[offset + 4:offset + 8]
        chunk = raw[offset + 8:end]
        check(zlib.crc32(kind + chunk) == int.from_bytes(raw[end:end + 4], "big"), "icon")
        if offset == 8:
            check(kind == b"IHDR" and size == 13, "icon")
            check(all(1 <= int.from_bytes(chunk[i:i + 4], "big") <= 512 for i in (0, 4)), "icon")
        elif kind in (b"IHDR", b"acTL"):
            raise ValueError("icon")
        elif kind == b"IDAT":
            data.extend(chunk)
        elif kind == b"IEND":
            check(not size and end + 4 == len(raw) and data, "icon")
            # 512 x 512 RGBA16 with filter bytes including Adam7 passes.
            stream = zlib.decompressobj()
            pixels = stream.decompress(data, 512 * 512 * 8 + 2048)
            check(pixels and stream.eof and not stream.unused_data, "icon")
            return
        offset = end + 4
    raise ValueError("icon")


def nonempty(value):
    # JavaScript trim() also treats U+FEFF as whitespace.
    return isinstance(value, str) and bool(value.replace("\ufeff", "").strip())


def label(value, length):
    return nonempty(value) and len(value.encode("utf-16-le")) <= 2 * length


def translations(m, key):
    if key not in m:
        return []
    value = m[key]
    if isinstance(value, str):
        return [value]
    # A standard JSON schema cannot compare a property name with another field.
    check(m.get("default_locale") in value, "default_locale:" + key)
    return value.values()


def language_files(root, default):
    folder = root / "localization"
    check(not folder.is_symlink() and folder.is_dir(), "languages")
    pattern = re.compile(schema_spec("manifest.cv")["$defs"]["locale"]["pattern"])
    paths = []
    for path in folder.iterdir():
        if path.suffix == ".json":
            check(pattern.fullmatch(path.stem), "locale")
            paths.append("localization/" + path.name)
    check("localization/" + default + ".json" in paths, "default_locale")
    return paths


def check_ui(files, owner, default, languages):
    ui = document(files["ui/panels.json"], "ui")
    if "id" in ui:
        check(ui["id"].startswith(owner + ":ui:"), "namespace")
    fallback_path = "localization/" + default + ".json"
    fallback = document(files[fallback_path])
    check(isinstance(fallback, dict) and len(fallback) <= 2048, "labels")
    for path in languages:
        labels = fallback if path == fallback_path else document(files[path])
        check(isinstance(labels, dict) and len(labels) <= 2048, "labels")
        check(labels.keys() <= fallback.keys(), "languages")
        check(all(KEY.fullmatch(k) and label(v, 256) for k, v in labels.items()), "label")
    panels = set()
    targets = set()
    replaced = False
    for panel in ui["panels"]:
        name = panel["id"]
        check(name.startswith(owner + ":panel:") and name not in panels, "namespace")
        panels.add(name)
        check(panel["title"] in fallback, "title")
        target = panel["target"]
        if target == "hud":
            targets.add("hud.visible")
        slots = False
        for node in panel["children"]:
            check("label" not in node or node["label"] in fallback, "label")
            if node["type"] == "slots":
                check(not slots and target == "inventory" and node["bind"] == "backpack", "slots")
                slots = True
                targets.add("backpack.columns")
            if node["type"] == "progress":
                check(target == "hud" and node["bind"] == "capacity", "progress")
            if node["type"] == "button":
                check(target == "container" and node["action"] == "toggle", "button")
        if "replace" in panel:
            check(slots and not replaced, "replace")
            replaced = True
    return targets


def check_config(raw, targets):
    doc = document(raw, units=65536)
    check(isinstance(doc, dict) and doc.keys() == {"format", "fields"}, "config")
    fields = doc["fields"]
    check(type(doc["format"]) is int and doc["format"] == 1, "config")
    check(isinstance(fields, list) and 1 <= len(fields) <= 16, "config")
    keys = set()
    for field in fields:
        check(isinstance(field, dict), "field")
        key, target, labels = field.get("key"), field.get("target"), field.get("label")
        check(isinstance(key, str) and KEY.fullmatch(key) and key not in keys, "key")
        keys.add(key)
        check(isinstance(target, str) and target in targets, "target")
        targets.remove(target)
        check(isinstance(labels, dict) and labels.keys() == {"zh-CN", "en-US"}, "label")
        check(all(label(text, 96) for text in labels.values()), "label")
        common = {"key", "label", "type", "target", "default"}
        if target == "hud.visible":
            check(field.keys() == common and field["type"] == "boolean" and
                  type(field["default"]) is bool, "boolean")
        else:
            check(field.keys() == common | {"min", "max"} and field["type"] == "integer", "integer")
            check(all(type(field[k]) is int for k in ("min", "max", "default")), "integer")
            low, high = (1, 9) if target == "backpack.columns" else (0, 100)
            check(low <= field["min"] <= field["default"] <= field["max"] <= high, "range")


def check_tree(root, output, names):
    # Only descend into approved input directories after checking each parent.
    pending = [root]
    found = set()
    while pending:
        for path in pending.pop().iterdir():
            name = path.relative_to(root).as_posix()
            if name in (".git", ".github", ".gitignore") or path.name == ".DS_Store":
                continue
            check(not path.is_symlink(), "link")
            if name == "README.md" and name not in names:
                continue
            if path.is_dir():
                needed = any(entry.startswith(name + "/") for entry in names)
                if path == output or (name == "dist" and not needed):
                    check(not needed, "output")
                    continue
                check(needed, "file:" + name)
                pending.append(path)
            else:
                check(name in names, "file:" + name)
                found.add(name)
    # Require the same spelling even on a case-insensitive source filesystem.
    check(found == names, "path")


def collect(root, output):
    raw = read(root, MANIFEST, LIMIT)
    m = document(raw, "manifest.cv", units=65536)
    check(type(m["format"]) is int and all(type(n) is int for n in m["version"]), "version")
    default = m.get("default_locale", "zh-CN")
    check(all(label(text, 96) for text in translations(m, "name")), "name")
    check(all(nonempty(text) for text in translations(m, "short_desc")), "short_desc")
    descriptions = translations(m, "long_desc")
    for key in ("author", "license"):
        if key in m:
            check(nonempty(m[key]), key)
    check(not {"script", "engine", "dependencies", "conflicts"}.intersection(m), "unsupported")
    mod = "mod" in m["type"]
    resources = m.get("resources", [])
    check(set(resources) <= {"theme", "shader"}, "resources")
    required = {m["icon"]: 131072}
    for path in descriptions:
        required[path] = 131072
    if "config" in m:
        required[m["config"]] = LIMIT
    if (root / "LICENSE").exists():
        required["LICENSE"] = LIMIT
    if mod:
        required["ui/panels.json"] = 32768
        languages = language_files(root, default)
        required.update(dict.fromkeys(languages, LIMIT))
    if "theme" in resources:
        required["resources/ui/theme.json"] = 4096
    if "shader" in resources:
        required["resources/effects.json"] = 4096

    check(len(required) < 2048, "size")
    check(len({path.lower() for path in required}) == len(required), "path")
    check_tree(root, output, {MANIFEST, *required})
    files = {MANIFEST: raw}
    remaining = LIMIT - len(raw)
    for path, limit in required.items():
        files[path] = read(root, path, min(limit, remaining))
        remaining -= len(files[path])
    check_icon(files[m["icon"]])
    # Client storage serializes the icon as base64 and all other files as UTF-8.
    source = {path: (base64.b64encode(data).decode() if path == m["icon"] else data.decode("utf-8"))
              for path, data in files.items()}
    check(len(json.dumps(source, ensure_ascii=False, separators=(",", ":")).encode()) <= LIMIT, "size")
    # The same Markdown file can be referenced by more than one language.
    # The archive stores one copy but the host can materialize every translation.
    check(sum(len(files[path]) for path in descriptions) <= 512 * 1024, "size")
    check(all(nonempty(source[path]) for path in descriptions), "long_desc")
    targets = check_ui(files, m["id"], default, languages) if mod else set()
    if "theme" in resources:
        document(files["resources/ui/theme.json"], "theme")
    if "shader" in resources:
        graph = document(files["resources/effects.json"])
        check(graph == {"passes": [{"op": "bloom", "input": "color", "output": "glow"}]}, "graph")
        targets.add("bloom.intensity")
    if "config" in m:
        check_config(files[m["config"]], targets)
    version = ".".join(map(str, m["version"]))
    return f"{m['id']}-{version}.cvpack", files


def build(root, output):
    check(root.is_dir() and not root.is_symlink() and not output.is_symlink(), "path")
    root, output = root.resolve(), output.resolve()
    check(output != root, "output")
    name, files = collect(root, output)
    output.mkdir(parents=True, exist_ok=True)
    target = output / name
    check(not target.is_symlink(), "link")
    with tempfile.TemporaryDirectory(dir=output) as temp:
        archive = Path(temp) / name
        with zipfile.ZipFile(archive, "w") as bundle:
            for path in sorted(files):
                entry = zipfile.ZipInfo(path, (1980, 1, 1, 0, 0, 0))
                entry.create_system = 3
                entry.external_attr = 0o100644 << 16
                bundle.writestr(entry, files[path])
        archive.replace(target)
    return target


if __name__ == "__main__":
    try:
        check(len(sys.argv) == 3, "arguments")
        package = build(Path(sys.argv[1]), Path(sys.argv[2]))
    except (OSError, UnicodeError, json.JSONDecodeError, zlib.error, RecursionError):
        sys.exit('{"ok":false,"code":"read"}')
    except ValueError as error:
        sys.exit(json.dumps({"ok": False, "code": str(error)}))
    print(json.dumps({"ok": True, "path": str(package)}))
