"""Build and verify S1 server archives or the standalone SDK."""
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
target = sys.argv[1]
sdk = target == "sdk"
windows = "windows" in target
platform = "windows" if windows else "macos" if "apple" in target else "linux"
arch = target.split("-")[0]
dest = root / "dist" / "samples"
dest.mkdir(parents=True, exist_ok=True)
name = f"mod_sdk-{version}" if sdk else f"craftverse-server-{version}-{platform}-{arch}"
binary = "craftverse-server" + (".exe" if windows else "")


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
    path = source / "manifest.cv.json"
    path.write_text(json.dumps(manifest))
    command = [sys.executable, "cvpack.py", source, source / "dist"]
    archive = Path(json.loads(run(*command, cwd=sdk_dir))["path"])
    original = archive.read_bytes()
    with zipfile.ZipFile(archive) as bundle:
        assert json.loads(bundle.read(path.name)) == manifest
        assert bundle.read("en.md") == b"# en" and bundle.read("zh-CN.md") == b"# zh-CN"
    for key in ("name", "short_desc", "long_desc"):
        path.write_text(json.dumps({**manifest, key: {"en": "en.md"}}))
        bad = subprocess.run(command, cwd=sdk_dir, capture_output=True, text=True)
        assert bad.returncode == 1 and json.loads(bad.stderr)["code"] == f"default_locale:{key}"
        assert archive.read_bytes() == original


with tempfile.TemporaryDirectory(prefix="Craftverse sample ") as tmp:
    stage = Path(tmp) / "stage"
    stage.mkdir()
    if sdk:
        sdk_dir = root / "mod_sdk"
        for pattern in ("*.md", "*.py", "schemas/*.json"):
            for path in sdk_dir.glob(pattern):
                output = stage / path.relative_to(sdk_dir)
                output.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy(path, output)
    else:
        subprocess.run(["cargo", "build", "--locked", "--release", "-p", "craftverse-server",
                        "--target", target], check=True)
        shutil.copy(Path(os.environ.get("CARGO_TARGET_DIR", "target")) / target / "release" / binary, stage)
    meta = dict(version=version, sha=sha, target=target, sample=True)
    (stage / "build.json").write_text(json.dumps(meta))
    archive = shutil.make_archive(str(dest / name), "zip" if sdk or windows else "gztar", stage)
    unpacked = Path(tmp) / "clean path"
    shutil.unpack_archive(archive, unpacked)
    assert json.loads((unpacked / "build.json").read_text()) == meta
    if sdk:
        assert not (unpacked / "examples").exists()
        for entry in ("AGENTS.md", "README.md", "workshop.md", "schemas/content-id.schema.json"):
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
    else:
        exe = unpacked / binary
        data = exe.read_bytes()
        magic = {"windows": b"MZ", "macos": b"\xcf\xfa\xed\xfe", "linux": b"\x7fELF"}
        assert data.startswith(magic[platform]) and version.encode() in data and sha.encode() in data
        if not windows:
            assert os.access(exe, os.X_OK)
        if sys.platform.startswith({"windows": "win", "macos": "darwin", "linux": "linux"}[platform]):
            assert f"{version} {sha} {platform} {arch}" in run(exe, "--version")
            for result in ["created", "restored"]:
                assert run(exe, "--probe", unpacked / "sample data").endswith(result)
            print("native restart passed", target)
        else:
            print("cross-build only", target)
    print(archive)
