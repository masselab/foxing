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

readme_text = readme.read_text()
SERVER_SOURCES = [p for p in pathlib.Path("crates").rglob("*.rs") if "/tests/" not in p.as_posix() and "crates/islands/" not in p.as_posix()]
READ_ENV = re.compile(r'\b(?:env::var|env::var_os|env_or|env_flag|non_blank_env)\(\s*"([A-Z][A-Z0-9_]+)"')
PASSED_ENV = re.compile(r'\.env\(\s*"([A-Z][A-Z0-9_]+)"')
documented_env = set()
for source in SERVER_SOURCES:
    text = source.read_text()
    for name in READ_ENV.findall(text) + PASSED_ENV.findall(text):
        documented_env.add((name, source.as_posix()))
    if "EnvFilter::try_from_default_env" in text or "EnvFilter::from_default_env" in text:
        documented_env.add(("RUST_LOG", source.as_posix()))
for line in pathlib.Path("Dockerfile").read_text().splitlines():
    for name in re.findall(r'(?:^ENV\s+|^\s+)([A-Z][A-Z0-9_]+)=', line):
        documented_env.add((name, "Dockerfile"))
for name in re.findall(r'^([A-Z][A-Z0-9_]+)=', pathlib.Path(".env.example").read_text(), re.M):
    documented_env.add((name, ".env.example"))
for name in re.findall(r'^# ([A-Z][A-Z0-9_]+)=', pathlib.Path(".env.example").read_text(), re.M):
    documented_env.add((name, ".env.example"))
for name in re.findall(r'\$\{([A-Z][A-Z0-9_]+)', pathlib.Path("compose.yaml").read_text()):
    documented_env.add((name, "compose.yaml"))
BUILD_ONLY_ENV = {"CARGO_TARGET_DIR"}
for name, origin in sorted(documented_env):
    if name not in BUILD_ONLY_ENV and f"`{name}" not in readme_text:
        errors.append(f"{origin}: environment variable {name} is not documented in README.md")

architecture = pathlib.Path("ARCHITECTURE.md")
architecture_text = architecture.read_text()
for path in sorted(set(re.findall(r'`((?:crates|scripts|ci|migrations|docs|\.github)(?:/[^`\s]*)?|[A-Za-z_]+\.(?:md|toml|yaml|yml)|Dockerfile)`', architecture_text))):
    if not pathlib.Path(path).exists():
        errors.append(f"ARCHITECTURE.md: {path} does not exist")
for crate in sorted(pathlib.Path("crates").iterdir()):
    if crate.is_dir() and f"### `crates/{crate.name}`" not in architecture_text:
        errors.append(f"ARCHITECTURE.md: crate crates/{crate.name} has no section in the code map")

if errors:
    print("\n".join(errors), file=sys.stderr)
    sys.exit(1)
print("Documentation includes, environment variables and architecture paths are consistent.")
PYEOF
