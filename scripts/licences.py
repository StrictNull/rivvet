#!/usr/bin/env python3
"""Writes the licences of all parts that go into a program: licences.py <folder with Cargo.toml> <file> [target].

Stops when a part has no licence that we have looked at, or when its text is missing."""

import json
import pathlib
import re
import subprocess
import sys

# Licences that let us hand out a program under MIT, as long as the text goes with it.
FINE = {
    "MIT", "MIT-0", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-1-Clause", "BSD-2-Clause", "BSD-3-Clause",
    "ISC", "Zlib", "0BSD", "Unlicense", "CC0-1.0", "BSL-1.0", "Unicode-3.0", "CDLA-Permissive-2.0", "NCSA", "bzip2-1.0.6",
}  # fmt: skip
# Also fine, when we say where the source of that part is.
WITH_SOURCE = {"MPL-2.0"}

MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the Software without restriction, including without limitation the
rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit
persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the
Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""


def fine(expression):
    """Whether one of the choices is fine. `AND` needs all of them, and binds closer than `OR`."""
    tokens = re.findall(r"[()]|[^\s()]+", expression.replace("/", " OR "))

    def either():
        good = both()
        while tokens and tokens[0] == "OR":
            tokens.pop(0)
            good = both() or good
        return good

    def both():
        good = one()
        while tokens and tokens[0] == "AND":
            tokens.pop(0)
            good = one() and good
        return good

    def one():
        if tokens[0] == "(":
            tokens.pop(0)
            good = either()
            tokens.pop(0)
            return good
        name = tokens.pop(0)
        if tokens and tokens[0] == "WITH":
            tokens.pop(0)
            name += " WITH " + tokens.pop(0)
        return name in FINE | WITH_SOURCE

    return either()


def parts(folder, target):
    """Every package that is built into the program. Tools for building and testing are not."""
    command = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target]
    told = json.loads(subprocess.run(command, cwd=folder, check=True, capture_output=True).stdout)
    packages = {package["id"]: package for package in told["packages"]}
    nodes = {node["id"]: node for node in told["resolve"]["nodes"]}
    todo, seen = list(told["workspace_default_members"]), set()
    while todo:
        name = todo.pop()
        if name in seen:
            continue
        seen.add(name)
        for need in nodes[name]["deps"]:
            if any(kind["kind"] is None for kind in need["dep_kinds"]):
                todo.append(need["pkg"])
    own = set(told["workspace_members"])
    found = [packages[name] for name in seen - own if packages[name]["source"]]
    return sorted(found, key=lambda package: (package["name"], package["version"]))


def texts(package):
    folder = pathlib.Path(package["manifest_path"]).parent
    names = re.compile(r"(licen[cs]e|copying|notice|unlicense|copyright)", re.I)
    files = [file for file in sorted(folder.iterdir()) if file.is_file() and names.match(file.name)]
    if package["license_file"]:
        files.append((folder / package["license_file"]).resolve())
    return [file.read_text(errors="replace").strip() for file in dict.fromkeys(files) if file.is_file()]


def main():
    folder, out = sys.argv[1:3]
    target = sys.argv[3] if len(sys.argv) > 3 else "aarch64-apple-darwin"
    by_text, wrong, without = {}, [], []
    for package in parts(folder, target):
        name = f"{package['name']} {package['version']}"
        licence = package["license"] or "no name"
        if not fine(licence):
            wrong.append(f"{name}: {licence}")
        found = texts(package)
        source = package["repository"] or f"https://crates.io/crates/{package['name']}"
        if not found:
            by = ", ".join(re.sub(r"\s*<.*?>", "", author) for author in package["authors"]) or "its authors"
            without.append(f"{name}. Copyright (c) {by}. {source}")
            if "MIT" not in re.findall(r"[\w.-]+", licence):
                wrong.append(f"{name}: {licence}, and it has no text")
        with_source = any(one in licence for one in WITH_SOURCE)
        for text in found:
            by_text.setdefault(text, []).append(f"{name} ({licence})" + (f". Its source: {source}" if with_source else ""))
    lines = ["rivvet is made with these parts. Thank you to everybody who made them.", ""]
    for text, names in sorted(by_text.items(), key=lambda one: one[1][0]):
        lines += ["=" * 80, *names, "", text, ""]
    if without:
        lines += ["=" * 80, "These parts are used under MIT, and have no text of their own:", "", *without, "", MIT]
    pathlib.Path(out).write_text("\n".join(lines) + "\n")
    print(f"{sum(map(len, by_text.values()))} texts of parts, {len(by_text)} different, {len(without)} without a text")
    if wrong:
        sys.exit("Look at these licences first:\n  " + "\n  ".join(wrong))


main()
