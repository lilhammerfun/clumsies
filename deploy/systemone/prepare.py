"""Build the read-only Ollaya model store from a verified local pull."""

import hashlib
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile

MANIFEST = Path("manifests/ollaya.dev/library/winnow/e4b")
DIGEST = "dd4bf88aa50bebb02e7a26fbebed14682befd037e3e89789ee22b9793f82d226"


def verify(path, expected):
    sha256 = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            sha256.update(chunk)
    if sha256.hexdigest() != expected:
        raise ValueError(f"unexpected digest for {path.name}")


def prepare(source, target):
    manifest = source / MANIFEST
    if target.exists():
        raise FileExistsError(f"{target} already exists")
    with tempfile.TemporaryDirectory(dir=target.parent) as staging:
        root = Path(staging)
        (root / MANIFEST.parent).mkdir(parents=True)
        (root / "blobs").mkdir()
        shutil.copyfile(manifest, root / MANIFEST)
        verify(root / MANIFEST, DIGEST)
        spec = json.loads((root / MANIFEST).read_bytes())
        for layer in [spec["config"], *spec["layers"]]:
            kind, digest = layer["digest"].split(":")
            if kind != "sha256":
                raise ValueError(f"unsupported hash {kind}")
            path = Path("blobs") / f"sha256-{digest}"
            shutil.copyfile(source / path, root / path)
            verify(root / path, digest)
        for path in root.rglob("*"):
            path.chmod(0o755 if path.is_dir() else 0o444)
        root.chmod(0o755)
        os.rename(root, target)


if __name__ == "__main__":
    prepare(Path(sys.argv[1]), Path(__file__).resolve().parent / "library")
