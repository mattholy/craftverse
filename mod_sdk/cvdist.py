"""Append one published .cvpack to a checkout of the dist branch."""
import hashlib
import io
import json
from pathlib import Path
import re
import sys
import zipfile


def require(ok, code):
    if not ok:
        raise ValueError(code)


def publish(tag, source, dest):
    require(re.fullmatch(r"v(?:0|[1-9][0-9]{0,8})(?:\.(?:0|[1-9][0-9]{0,8})){2}", tag), "tag")
    version = tag[1:]
    matches = list(source.glob("*.cvpack"))
    require(len(matches) == 1, "asset")
    asset = matches[0]
    require(asset.is_file() and not asset.is_symlink() and asset.stat().st_size <= 8 * 1024**2, "asset")
    data = asset.read_bytes()
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        name = "manifest.cv.json"
        require(archive.namelist().count(name) == 1 and archive.getinfo(name).file_size <= 65536, "manifest")
        manifest = json.loads(archive.read(name))
    ident = manifest["id"]
    require(re.fullmatch("[a-z0-9_-]{1,64}", ident), "id")
    numbers = manifest["version"]
    require(type(manifest["format"]) is int and manifest["format"] == 1, "format")
    require(isinstance(numbers, list) and all(type(n) is int for n in numbers)
            and ".".join(map(str, numbers)) == version, "version")
    require(asset.name == f"{ident}-{version}.cvpack", "filename")
    require(dest.is_dir() and not dest.is_symlink(), "output")
    index = dest / "index.json"
    target = dest / asset.name
    require(not index.is_symlink() and not target.is_symlink(), "link")
    catalog = {"format": 1, "id": ident, "versions": {}}
    if index.exists():
        catalog = json.loads(index.read_text("utf-8"))
        require(catalog["format"] == 1 and catalog["id"] == ident, "repository")
    versions = catalog["versions"]
    require(isinstance(versions, dict), "index")
    entry = {"file": asset.name, "size": len(data), "sha256": hashlib.sha256(data).hexdigest()}
    if version in versions or target.exists():
        require(versions.get(version) == entry and target.read_bytes() == data, "immutable")
        return
    versions[version] = entry
    with target.open("xb") as output:
        output.write(data)
    index.write_text(json.dumps(catalog, indent=2, sort_keys=True) + "\n", encoding="utf-8")


if __name__ == "__main__":
    try:
        require(len(sys.argv) == 4, "arguments")
        publish(sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3]))
    except Exception as error:
        code = str(error) if type(error) is ValueError else "input"
        sys.exit(json.dumps({"ok": False, "code": code}))
    print('{"ok":true}')
