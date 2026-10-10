#!/usr/bin/env bash
set -euo pipefail

python3.13 - << 'PYEOF'
import os
import re
import sys

DOC_ATTRIBUTE = re.compile(r'#\s*!?\s*\[\s*doc\s*=')

def find_rust_comments(source):
    comments = []
    i = 0
    n = len(source)
    line = 1
    
    while i < n:
        c = source[i]
        
        if c == '#' and DOC_ATTRIBUTE.match(source, i):
            end = source.find('\n', i)
            end = n if end == -1 else end
            comments.append((line, source[i:end].strip()))
            i = DOC_ATTRIBUTE.match(source, i).end()
            continue

        if c == '/' and i + 1 < n and source[i + 1] == '/':
            start = i
            start_line = line
            i += 2
            while i < n and source[i] != '\n':
                i += 1
            comments.append((start_line, source[start:i].strip()))
            continue
            
        if c == '/' and i + 1 < n and source[i + 1] == '*':
            start = i
            start_line = line
            i += 2
            depth = 1
            while i + 1 < n and depth > 0:
                if source[i] == '\n':
                    line += 1
                if source[i] == '/' and source[i + 1] == '*':
                    depth += 1
                    i += 2
                elif source[i] == '*' and source[i + 1] == '/':
                    depth -= 1
                    i += 2
                else:
                    i += 1
            comments.append((start_line, source[start:i].strip()))
            continue
            
        is_raw = False
        prefix_len = 0
        if source[i:i+2] == 'r"' or source[i:i+3] == 'br"':
            is_raw = True
            prefix_len = 2 if source[i] == 'r' else 3
            hashes = 0
        elif (source[i:i+2] == 'r#' or source[i:i+3] == 'br#'):
            p = i + (1 if source[i] == 'r' else 2)
            hashes = 0
            while p < n and source[p] == '#':
                hashes += 1
                p += 1
            if p < n and source[p] == '"':
                is_raw = True
                prefix_len = (p - i) + 1
        
        if is_raw:
            i += prefix_len
            closer = '"' + ('#' * hashes)
            while i <= n - len(closer):
                if source[i] == '\n':
                    line += 1
                if source[i:i+len(closer)] == closer:
                    i += len(closer)
                    break
                i += 1
            continue

        if c == '"' or (c == 'b' and i + 1 < n and source[i + 1] == '"'):
            if c == 'b':
                i += 1
            i += 1
            while i < n:
                if source[i] == '\n':
                    line += 1
                if source[i] == '\\':
                    i += 2
                    continue
                if source[i] == '"':
                    i += 1
                    break
                i += 1
            continue
            
        if c == '\'' and (i == 0 or not (source[i-1].isalnum() or source[i-1] == '_')):
            i += 1
            while i < n:
                if source[i] == '\\':
                    i += 2
                    continue
                if source[i] == '\'':
                    i += 1
                    break
                if source[i] == '\n':
                    break
                i += 1
            continue

        if c == '\n':
            line += 1
        i += 1
        
    return comments

def find_sql_comments(source):
    comments = []
    i = 0
    n = len(source)
    line = 1
    while i < n:
        c = source[i]
        if c == '-' and i + 1 < n and source[i + 1] == '-':
            start = i
            start_line = line
            i += 2
            while i < n and source[i] != '\n':
                i += 1
            comments.append((start_line, source[start:i].strip()))
            continue
        if c == '/' and i + 1 < n and source[i + 1] == '*':
            start = i
            start_line = line
            i += 2
            while i + 1 < n:
                if source[i] == '\n':
                    line += 1
                if source[i] == '*' and source[i + 1] == '/':
                    i += 2
                    break
                i += 1
            comments.append((start_line, source[start:i].strip()))
            continue
        if c == '\'':
            i += 1
            while i < n:
                if source[i] == '\n':
                    line += 1
                if source[i] == '\'':
                    if i + 1 < n and source[i + 1] == '\'':
                        i += 2
                        continue
                    i += 1
                    break
                i += 1
            continue
        if c == '\n':
            line += 1
        i += 1
    return comments

errors_found = 0
for root, _, files in os.walk("crates"):
    for f in files:
        if f.endswith(".rs"):
            p = os.path.join(root, f)
            with open(p, "r", encoding="utf-8") as file:
                res = find_rust_comments(file.read())
                if res:
                    errors_found += len(res)
                    print(f"FAIL: {p} contains {len(res)} comment(s):")
                    for line_no, snippet in res:
                        print(f"  Line {line_no}: {snippet[:80]}")

for root, _, files in os.walk("migrations"):
    for f in files:
        if f.endswith(".sql"):
            p = os.path.join(root, f)
            with open(p, "r", encoding="utf-8") as file:
                res = find_sql_comments(file.read())
                if res:
                    errors_found += len(res)
                    print(f"FAIL: {p} contains {len(res)} comment(s):")
                    for line_no, snippet in res:
                        print(f"  Line {line_no}: {snippet[:80]}")

if errors_found > 0:
    print(f"\nTotal comment violations detected: {errors_found}")
    sys.exit(1)
else:
    print("Zero-comment gate PASSED: 0 comments in crates/ and migrations/.")
    sys.exit(0)
PYEOF
