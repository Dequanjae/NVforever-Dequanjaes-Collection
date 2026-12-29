#!/usr/bin/env python3
"""Attach notices/docs to fnvtool's package and emit corresponding source."""
from pathlib import Path
import hashlib
import json
import tomllib
import zipfile

project = Path(__file__).resolve().parents[1]
artifacts = project.parent / "artifacts"
version = tomllib.loads((project / "Cargo.toml").read_text())["package"]["version"]
runtime = artifacts / f"nvforever-movement-{version}.zip"
source = artifacts / f"nvforever-movement-{version}-source.zip"
base = "NVForever/CodeMods/nvforever-movement/"
required = {base + name for name in ("codemod.toml", "config.toml", "mod.wasm")}
with zipfile.ZipFile(runtime) as archive:
    names = archive.namelist()
    assert len(names) == len(set(names)), "Duplicate runtime archive entries"
    assert archive.testzip() is None
    content = {name: archive.read(name) for name in required}
for name in required:
    assert content[name] == (project / name.removeprefix(base)).read_bytes()
for name in (
    "README.md", "LICENSE", "PROVENANCE.md", "THIRD_PARTY_NOTICES.md",
    "SOURCE_BUILD.md", "VERSION.md", "VALIDATION.md", "VALIDATION.json",
):
    content[base + name] = (project / name).read_bytes()
for path in sorted((project / "THIRD_PARTY_LICENSES").rglob("*")):
    if path.is_file():
        content[base + path.relative_to(project).as_posix()] = path.read_bytes()
with zipfile.ZipFile(runtime, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
    for name, data in sorted(content.items()):
        archive.writestr(name, data)

roots = {"src", "tests", "tools", ".cargo", "vendor", "THIRD_PARTY_LICENSES"}
assert (project / ".cargo/config.toml").is_file(), "Offline source configuration missing"
assert (project / "vendor/registry").is_dir(), "Vendored registry missing"
files = []
for path in sorted(project.rglob("*")):
    rel = path.relative_to(project)
    if any(part in {"target", ".git", "__pycache__"} for part in rel.parts):
        continue
    if not path.is_file() or path.is_symlink():
        continue
    if rel.parts[0] in roots or (len(rel.parts) == 1 and (
        path.suffix == ".md" or path.name in {
            "Cargo.toml", "Cargo.lock", "codemod.toml", "config.toml", "LICENSE"
        }
    )):
        assert path.name not in {"movement-bind.tsv", "movement-native.tsv"}
        files.append(path)
prefix = f"nvforever-movement-{version}-source/"
with zipfile.ZipFile(source, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
    for path in files:
        archive.write(path, prefix + path.relative_to(project).as_posix())

report = {}
for path in (runtime, source):
    with zipfile.ZipFile(path) as archive:
        names = archive.namelist()
        assert len(names) == len(set(names)), "Duplicate archive entries"
        assert archive.testzip() is None, "CRC failure"
        assert not any(name.startswith("/") or ".." in Path(name).parts for name in names)
        report[path.name] = {
            "path": str(path), "entries": len(names), "bytes": path.stat().st_size,
            "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
        }
report["mod_wasm_sha256"] = hashlib.sha256((project / "mod.wasm").read_bytes()).hexdigest()
(artifacts / f"release-{version}.json").write_text(json.dumps(report, indent=2) + "\n")
print(json.dumps(report, indent=2))
