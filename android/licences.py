#!/usr/bin/env python3
"""Writes the licences of everything packed in the phone app. Reads `cargo metadata` from stdin.
Each text is there once, below the names of the libraries that use it."""
import json, os, sys

packages = [p for p in json.load(sys.stdin)["packages"] if p["name"] != "todayclasses"]
texts, plain, apache = {}, [], ""
for p in sorted(packages, key=lambda p: p["name"]):
    folder = os.path.dirname(p["manifest_path"])
    files = sorted(f for f in os.listdir(folder) if any(w in f.upper() for w in ("LICEN", "COPYING", "NOTICE")) and os.path.isfile(os.path.join(folder, f)))
    name = f'{p["name"]} {p["version"]} ({p["license"]})'
    if not files:
        plain.append(name)
    for f in files:
        with open(os.path.join(folder, f), encoding="utf-8") as t:
            text = "\n".join(line.rstrip() for line in t.read().strip().splitlines())
        if "TERMS AND CONDITIONS FOR USE" in text and "How to apply" in text:
            # The same long text with small differences in its last lines.
            apache = apache or text
            continue
        texts.setdefault(text, []).append(name)
if not apache:
    sys.exit("licences.py: found no Apache-2.0 text")

line = "\n\n" + "-" * 40 + "\n\n"
print("Turku Classes is free software under the MIT licence. It uses these libraries, with thanks to their authors.\n")
print("Under the Apache License 2.0: AndroidX (Compose, Glance, WorkManager and others), Kotlin and kotlinx libraries,")
print("JetBrains annotations, Guava and JSpecify. The Rust standard library: MIT or Apache License 2.0.\n")
print("Rust libraries, where \"or\" means that either licence can be chosen:\n")
print("\n".join(f'- {p["name"]} {p["version"]}: {p["license"]}' for p in sorted(packages, key=lambda p: p["name"])))
for text, names in texts.items():
    print(line + "\n".join(names) + "\n\n" + text)
print(line + "Apache License 2.0, for the libraries that name it above\n\n" + apache)
