"""Writes the map with which clang-cl and lld-link find the Windows headers and libraries whatever the case of their
names: Windows asks for windows.h and kernel32.lib, and the disk has Windows.h and kernel32.Lib."""

import json
import os
import sys
import tempfile


def entries(folder):
    found = sorted(os.scandir(folder), key=lambda entry: entry.name)
    return [
        {"name": entry.name, "type": "directory", "contents": entries(entry.path)}
        if entry.is_dir()
        else {"name": entry.name, "type": "file", "external-contents": entry.path}
        for entry in found
    ]


def main():
    to, *folders = sys.argv[1:]
    roots = [{"name": folder, "type": "directory", "contents": entries(folder)} for folder in folders]
    # Two builds may start at once, each in its own container: neither may read the other's half-written map.
    with tempfile.NamedTemporaryFile("w", encoding="utf-8", dir=os.path.dirname(to), delete=False) as out:
        json.dump({"version": 0, "case-sensitive": "false", "roots": roots}, out)
    os.replace(out.name, to)


main()
