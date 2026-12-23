#!/usr/bin/env python3
"""Write the updates list for a Blank release from the files on its release."""

import hashlib
import json
import sys
from pathlib import Path

BASE_URL = "https://github.com/runblank/blank/releases/download"
DOWNLOADS = [
    ("aarch64-apple-darwin", "Blank-{version}-mac.zip", True),
    ("x86_64-apple-darwin", "Blank-{version}-mac.zip", True),
    ("x86_64-pc-windows-msvc", "Blank-{version}-windows-x64-setup.exe", False),
    ("x86_64-unknown-linux-gnu", "Blank-{version}-linux-x86_64.AppImage", True),
    ("aarch64-unknown-linux-gnu", "Blank-{version}-linux-aarch64.AppImage", True),
]


def fail(message):
    raise SystemExit(f"error: {message}")


def digest(path):
    sha = hashlib.sha256()
    with path.open("rb") as file:
        for chunk in iter(lambda: file.read(1 << 20), b""):
            sha.update(chunk)
    return sha.hexdigest()


def parse(arguments):
    values = {}
    while arguments:
        flag = arguments[0]
        if flag not in ("--version", "--files", "--out") or len(arguments) < 2 or not arguments[1]:
            fail("usage: updates_list.py --version VERSION --files FOLDER --out FOLDER")
        values[flag] = arguments[1]
        arguments = arguments[2:]
    for flag in ("--version", "--files", "--out"):
        if flag not in values:
            fail("usage: updates_list.py --version VERSION --files FOLDER --out FOLDER")
    return values["--version"], Path(values["--files"]), Path(values["--out"])


def main():
    version, files, out = parse(sys.argv[1:])
    if not version or any(char in version for char in ("/", "\n", "\r")):
        fail("the version may not be empty or contain a slash or a line break")
    if not files.is_dir():
        fail(f"the release files folder does not exist: {files}")
    if out.exists() and not out.is_dir():
        fail(f"the output path is not a folder: {out}")
    downloads = []
    for target, pattern, required in DOWNLOADS:
        name = pattern.format(version=version)
        path = files / name
        if not path.is_file():
            if required:
                fail(f"the release file {name} is missing from {files}")
            print(
                f"warning: {name} is not on the release, so {target} is left out of the updates list.",
                file=sys.stderr,
            )
            continue
        downloads.append(
            {
                "target": target,
                "url": f"{BASE_URL}/v{version}/{name}",
                "size": path.stat().st_size,
                "sha256": digest(path),
            }
        )
    out.mkdir(parents=True, exist_ok=True)
    output = out / "updates.json"
    output.write_text(
        json.dumps({"version": version, "downloads": downloads}, indent=2) + "\n",
        encoding="utf-8",
    )
    print(f"wrote {len(downloads)} downloads to {output}")


if __name__ == "__main__":
    main()
