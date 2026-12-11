"""Prints `-p NAME -p NAME ...` for the packages whose version is not on crates.io."""

import json
import subprocess
import sys
import urllib.error
import urllib.request


def published_versions(name):
    # All names are longer than three letters, so this is where the index has them.
    url = f"https://index.crates.io/{name[:2]}/{name[2:4]}/{name}"
    request = urllib.request.Request(url, headers={"User-Agent": "release workflow"})
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            return {json.loads(line)["vers"] for line in response}
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return set()
        raise


metadata = subprocess.run(
    ["cargo", "metadata", "--no-deps", "--format-version", "1"],
    check=True,
    stdout=subprocess.PIPE,
)
arguments = []
for package in json.loads(metadata.stdout)["packages"]:
    name, version = package["name"], package["version"]
    if package["publish"] is not None:
        continue
    is_new = version not in published_versions(name)
    print(f"{name} {version} is {'new' if is_new else 'published already'}", file=sys.stderr)
    if is_new:
        arguments += ["-p", name]
print(*arguments)
