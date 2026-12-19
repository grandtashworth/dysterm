#!/usr/bin/env python3
"""Collect the licences of everything built into the binary.

    python3 packaging/notices.py > target/THIRD-PARTY.txt

The libraries ask that their notices travel with copies of them. This reads the
exact set in Cargo.lock for the target, build-time-only crates left out.
"""

import json
import pathlib
import subprocess
import sys

TARGET = "x86_64-unknown-linux-gnu"
ROOT = pathlib.Path(__file__).resolve().parent.parent


def linked():
    raw = subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET], cwd=ROOT
    )
    data = json.loads(raw)
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    root, seen, stack = data["resolve"]["root"], set(), [data["resolve"]["root"]]
    while stack:
        at = stack.pop()
        if at in seen:
            continue
        seen.add(at)
        stack += [d["pkg"] for d in nodes[at]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    packages = [p for p in data["packages"] if p["id"] in seen and p["id"] != root]
    return sorted(packages, key=lambda p: (p["name"], p["version"]))


def texts(package):
    folder = pathlib.Path(package["manifest_path"]).parent
    names = ("license", "licence", "copying", "copyright", "notice", "unlicense")
    found = [f for f in sorted(folder.iterdir()) if f.is_file() and f.name.lower().startswith(names)]
    return [f.read_text("utf-8", "replace").strip() for f in found]


def main():
    out, used, bare = [], {}, []
    for p in linked():
        label = f"{p['name']} {p['version']}"
        found = texts(p)
        if not found:
            by = ", ".join(a.split(" <")[0] for a in p["authors"]) or "its authors"
            bare.append(f"  {label}: {p['license']}, by {by}. {p['repository'] or ''}".rstrip())
        for text in found:
            used.setdefault(text, []).append(label)
    rule = "=" * 78
    out.append("Dysterm is built with the libraries below. Each keeps its own licence.\n")
    for text, labels in used.items():
        out += [rule, ", ".join(labels), rule, "", text, ""]
    out += [rule, "These packages carry no licence file. They declare:", rule, "", *bare]
    sys.stdout.reconfigure(encoding="utf-8")
    print("\n".join(out))
    print(f"{len(used)} texts, {len(bare)} packages without one", file=sys.stderr)


if __name__ == "__main__":
    main()
