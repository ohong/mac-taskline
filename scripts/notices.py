"""Collect license texts from the locked, unmodified Cargo packages we build."""
import json
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

packages = {}
for target in filter(None, sys.argv[1:]):
    data = subprocess.check_output([
        "cargo", "metadata", "--format-version", "1", "--locked",
        "--offline", "--filter-platform", target,
    ])
    for package in json.loads(data)["packages"]:
        if package["source"]:
            packages[package["id"]] = package

print("Taskline · Cargo dependencies and build tools")
print("Original source archives, including MPL-2.0 components, are linked below.")
print("All components retain their respective licenses.\n")
notices = defaultdict(list)
for key, package in sorted(packages.items()):
    root = Path(package["manifest_path"]).parent
    name, version = package["name"], package["version"]
    title = f"{name} {version}"
    print(f"{title} — {package['license'] or 'See included license'}")
    print(f"https://crates.io/api/v1/crates/{name}/{version}/download")
    files = [path for path in sorted(root.iterdir()) if path.is_file() and
             path.name.lower().startswith(("license", "licence", "copying", "notice", "unlicense"))]
    for path in files:
        notices[path.read_text(errors="replace").strip()].append(title)
    if not files:
        authors = ", ".join(a.split("<")[0].strip() for a in package["authors"])
        print(authors or f"{name} contributors")
        if package["license"] == "MIT":
            notices["Permission is hereby granted" + Path("LICENSE").read_text().split(
                "Permission is hereby granted", 1)[1]].append(title)
        elif "Apache-2.0" in (package["license"] or ""):
            gpui = next(p for p in packages.values() if p["name"] == "gpui")
            apache = Path(gpui["manifest_path"]).parent / "LICENSE-APACHE"
            notices[apache.read_text().strip()].append(title)
        else:
            print(f"https://spdx.org/licenses/{package['license']}.html")
    print()
for text, names in notices.items():
    print("—" * 60, ", ".join(names), text, sep="\n\n", end="\n\n")
