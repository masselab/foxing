#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

python3 - << 'PYEOF'
import pathlib
import re
import sys

INCLUDE = re.compile(r'\{\{#include\s+([^}:\s]+)(?::([A-Za-z0-9_-]+))?\s*\}\}')
SKIPPED_SECTIONS = {"License"}

errors = []
src = pathlib.Path("docs/src")
used = {}

for page in sorted(src.rglob("*.md")):
    for path, anchor in INCLUDE.findall(page.read_text()):
        target = (page.parent / path).resolve()
        if not target.is_file():
            errors.append(f"{page}: included file {path} does not exist")
            continue
        if anchor:
            text = target.read_text()
            for marker in (f"ANCHOR: {anchor}", f"ANCHOR_END: {anchor}"):
                if text.count(marker) != 1:
                    errors.append(f"{page}: {target.name} needs exactly one '{marker}'")
            used.setdefault(target, set()).add(anchor)

readme = pathlib.Path("README.md").resolve()
open_anchors = []
for number, line in enumerate(readme.read_text().splitlines(), 1):
    start = re.search(r'ANCHOR: ([A-Za-z0-9_-]+)', line)
    end = re.search(r'ANCHOR_END: ([A-Za-z0-9_-]+)', line)
    if start:
        open_anchors.append(start.group(1))
    elif end and end.group(1) in open_anchors:
        open_anchors.remove(end.group(1))
    elif line.startswith("## "):
        title = line[3:].strip()
        published = [a for a in open_anchors if a in used.get(readme, set())]
        if title not in SKIPPED_SECTIONS and not published:
            errors.append(f"README.md:{number}: section '{title}' is not on the documentation site; wrap it in an ANCHOR used by a page in docs/src")

if errors:
    print("\n".join(errors), file=sys.stderr)
    sys.exit(1)
print("Documentation includes are consistent.")
PYEOF
