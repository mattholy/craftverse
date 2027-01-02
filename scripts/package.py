"""Build and verify the standalone Mod SDK in a clean directory."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import zipfile

root = Path.cwd()
fixtures = root / "tests/fixtures/packs"
builtin = root / "game/builtin"
version = os.environ["CV_VERSION"]
sha = os.environ["GITHUB_SHA"]
parser = argparse.ArgumentParser()
parser.add_argument("target", choices=["sdk"])
parser.add_argument("--release", action="store_true")
release = parser.parse_args().release
dest = root / "dist" / ("release" if release else "samples")
dest.mkdir(parents=True, exist_ok=True)
name = f"mod_sdk-{version}"


def run(*args, **kwargs):
    return subprocess.check_output(args, text=True, **kwargs).strip()


def check_block_cases(sdk_dir):
    # Exercise the shipped validator against the same fixtures as the Rust loader.
    scratch = sdk_dir.parent / "example copy"
    shutil.copytree(fixtures / "salt-brick", scratch)
    block = scratch / "data/blocks/salt_brick.json"
    original = block.read_text(encoding="utf-8")
    for expected, pointer, replacement in json.loads((root / "tests/fixtures/block-cases.json").read_text()):
        sample = json.loads(original)
        target = sample
        *parents, key = pointer.lstrip("/").split("/")
        for name in parents:
            target = target[int(name) if isinstance(target, list) else name]
        target[int(key) if isinstance(target, list) else key] = replacement
        block.write_text(json.dumps(sample), encoding="utf-8")
        result = subprocess.run([sys.executable, "validate.py", scratch], cwd=sdk_dir,
                                capture_output=True, text=True)
        assert result.returncode == (0 if expected == "valid" else 1), (pointer, result)
        if expected == "invalid":
            assert json.loads(result.stderr)["ok"] is False


def check_pack_locales(sdk_dir):
    # Exercise the extracted SDK without shipping a sample project or relying
    # on the adjacent backpack repository being present in CI.
    source = sdk_dir.parent / "localized ui"
    (source / "assets").mkdir(parents=True)
    shutil.copy(builtin / "trail/icon.png", source / "assets/icon.png")
    shutil.copytree(builtin / "trail/ui", source / "ui")
    shutil.copytree(builtin / "trail/localization", source / "localization")
    (source / "localization/en-US.json").write_text('{"title":"Trail"}')
    for tag in ("en", "zh-CN"):
        (source / f"{tag}.md").write_text(f"# {tag}")
    manifest = dict(format=1, id="trail", type=["mod"], version=[1, 0, 1],
                    icon="assets/icon.png", default_locale="zh-CN",
                    name={"zh-CN": "行囊", "en": "Trail"}, short_desc={"zh-CN": "整理背包"},
                    long_desc={"zh-CN": "zh-CN.md", "en": "en.md"})
    (source / ".github/workflows").mkdir(parents=True)
    shutil.copy(sdk_dir / "publish-dist.yml", source / ".github/workflows")
    shutil.copy(sdk_dir / "cvdist.py", source / ".github")
    path = source / "manifest.cv.json"
    path.write_text(json.dumps(manifest))
    command = [sys.executable, "cvpack.py", source, source / "dist"]
    archive = Path(json.loads(run(*command, cwd=sdk_dir))["path"])
    original = archive.read_bytes()
    with zipfile.ZipFile(archive) as bundle:
        assert json.loads(bundle.read(path.name)) == manifest
        assert bundle.read("en.md") == b"# en" and bundle.read("zh-CN.md") == b"# zh-CN"
        assert all(not name.startswith(".github/") for name in bundle.namelist())
    dist = sdk_dir.parent / "dist checkout"
    dist.mkdir()
    publish = [sys.executable, source / ".github/cvdist.py", "v1.0.1", archive.parent, dist]
    for _ in range(2):
        assert json.loads(run(*publish)) == {"ok": True}
    assert (dist / archive.name).read_bytes() == original
    assert json.loads((dist / "index.json").read_text())["versions"]["1.0.1"]["file"] == archive.name
    archive.write_bytes(original + b"x")
    result = subprocess.run(publish, capture_output=True, text=True)
    assert result.returncode and json.loads(result.stderr)["code"] == "immutable"
    assert (dist / archive.name).read_bytes() == original
    archive.write_bytes(original)
    for key in ("name", "short_desc", "long_desc"):
        path.write_text(json.dumps({**manifest, key: {"en": "en.md"}}))
        bad = subprocess.run(command, cwd=sdk_dir, capture_output=True, text=True)
        assert bad.returncode == 1 and json.loads(bad.stderr)["code"] == f"default_locale:{key}"
        assert archive.read_bytes() == original


with tempfile.TemporaryDirectory(prefix="Craftverse sample ") as tmp:
    stage = Path(tmp) / "stage"
    stage.mkdir()
    sdk_dir = root / "mod_sdk"
    for pattern in ("*.md", "*.py", "publish-dist.yml", "schemas/*.json"):
        for path in sdk_dir.glob(pattern):
            output = stage / path.relative_to(sdk_dir)
            output.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(path, output)
    meta = dict(version=version, sha=sha, target="sdk", sample=not release)
    (stage / "build.json").write_text(json.dumps(meta))
    archive = shutil.make_archive(str(dest / name), "zip", stage)
    unpacked = Path(tmp) / "clean path"
    shutil.unpack_archive(archive, unpacked)
    assert json.loads((unpacked / "build.json").read_text()) == meta
    assert not (unpacked / "examples").exists()
    for entry in ("AGENTS.md", "README.md", "workshop.md", "cvpack.py", "cvpack.md", "cvdist.py", "publish-dist.yml",
                  "schemas/manifest.cv.schema.json", "schemas/content-id.schema.json"):
        assert (unpacked / entry).read_bytes() == (sdk_dir / entry).read_bytes()
    for example in ("wind-brick", "salt-brick", "bay", "salt-coast"):
        subprocess.run([sys.executable, "validate.py", fixtures / example], cwd=unpacked, check=True)
    check_block_cases(unpacked)
    check_pack_locales(unpacked)
    for package in (builtin / "trail", builtin / "pine", fixtures / "salt-coast"):
        result = run(sys.executable, "validate_ui.py", package, cwd=unpacked)
        assert json.loads(result) == {"ok": True, "id": "coast" if package.name == "salt-coast" else package.name}
    trail = Path(tmp) / "invalid trail"
    shutil.copytree(builtin / "trail", trail)
    panels = trail / "ui/panels.json"
    invalid = json.loads(panels.read_text())
    invalid["panels"][0]["id"] = "other:panel:welcome"
    panels.write_text(json.dumps(invalid))
    rejected = subprocess.run([sys.executable, "validate_ui.py", trail],
                              cwd=unpacked, capture_output=True, text=True)
    assert rejected.returncode == 1 and json.loads(rejected.stdout)["code"] == "namespace"
    print(archive)
