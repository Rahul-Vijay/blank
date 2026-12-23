#!/usr/bin/env python3
"""Check a build number or write editors.json for Blank's editor release."""

import hashlib
import json
import re
import sys
from pathlib import Path

KINDS = ["sheet", "word", "pdf"]
TARGETS = [
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "x86_64-pc-windows-msvc",
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
]
FIELDS = ["kind", "target", "wire_version", "build", "url", "size", "sha256"]
BASE_URL = "https://github.com/runblank/blank/releases/download/editors"
PROTOCOL = Path(__file__).resolve().parent.parent / "crates/blank_editor_wire/src/protocol.rs"

def fail(message):
    raise SystemExit(f"error: {message}")

def build_number(text):
    if not re.fullmatch(r"[1-9][0-9]*", text):
        fail(f"the build number must be a whole number above zero, not {text!r}")
    return int(text)

def load(path):
    if path is None:
        return []
    try:
        entries = json.loads(Path(path).read_text(encoding="utf-8"))["editors"]
    except (OSError, ValueError, KeyError, TypeError) as error:
        fail(f"could not read the earlier list {path}: {error}")
    if not isinstance(entries, list):
        fail(f"the earlier list {path} has no editors array")
    normalized = []
    for entry in entries:
        if not isinstance(entry, dict) or set(entry) != set(FIELDS):
            fail(f"an entry in {path} does not have exactly the fields {', '.join(FIELDS)}")
        if entry["kind"] not in KINDS or entry["target"] not in TARGETS:
            fail(f"an entry in {path} names an unknown kind or system")
        if type(entry["build"]) is not int or entry["build"] < 0:
            fail(f"an entry in {path} has no build number")
        normalized.append({field: entry[field] for field in FIELDS})
    return normalized

def check(build, entries):
    highest = max((entry["build"] for entry in entries), default=0)
    if build <= highest:
        fail(f"build {build} is not higher than the last build used, {highest}")

def wire_version():
    try:
        source = PROTOCOL.read_text(encoding="utf-8")
    except OSError as error:
        fail(f"could not read {PROTOCOL}: {error}")
    match = re.search(r"pub\s+const\s+WIRE_VERSION\s*:\s*u32\s*=\s*(\d+)\s*;", source)
    if match is None:
        fail(f"could not find WIRE_VERSION in {PROTOCOL}")
    return int(match.group(1))

def digest(path):
    sha = hashlib.sha256()
    with path.open("rb") as file:
        for chunk in iter(lambda: file.read(1 << 20), b""):
            sha.update(chunk)
    return sha.hexdigest()

def write(build, artifacts, output_path, existing_path=None):
    entries = load(existing_path)
    check(build, entries)
    version = wire_version()
    grouped = {}
    for entry in entries:
        grouped.setdefault((entry["kind"], entry["target"]), {})[entry["build"]] = entry
    for kind in KINDS:
        for target in TARGETS:
            name = f"{kind}-{target}-{build}.gz"
            path = Path(artifacts) / name
            if path.is_file():
                grouped.setdefault((kind, target), {})[build] = {
                    "kind": kind,
                    "target": target,
                    "wire_version": version,
                    "build": build,
                    "url": f"{BASE_URL}/{name}",
                    "size": path.stat().st_size,
                    "sha256": digest(path),
                }
    kept = []
    for kind in KINDS:
        for target in TARGETS:
            builds = grouped.get((kind, target), {})
            newest = sorted(builds.values(), key=lambda entry: entry["build"], reverse=True)
            kept.extend(newest[:3])
    output = Path(output_path)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps({"editors": kept}, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {len(kept)} entries to {output}")

def main():
    usage = "usage: editors_list.py check BUILD [LIST] | write BUILD ARTIFACTS OUTPUT [LIST]"
    if len(sys.argv) < 3:
        fail(usage)
    command, build = sys.argv[1], build_number(sys.argv[2])
    rest = sys.argv[3:]
    if command == "check" and len(rest) <= 1:
        check(build, load(rest[0] if rest else None))
        print(f"build {build} is ready to use")
    elif command == "write" and 2 <= len(rest) <= 3:
        write(build, *rest)
    else:
        fail(usage)

if __name__ == "__main__":
    main()
