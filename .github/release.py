"""Keeps the versions in the documents right.

release.py check                        they agree with each other and with every Cargo.toml
release.py check nexaccess-unix-v0.6.0  and they are ready for the release of this tag
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ADAPTERS = ("nexaccess-unix", "nexaccess-macos", "nexaccess-windows")
# These have a CHANGELOG.md and NOTICE.md of their own.
WITH_OWN_DOCUMENTS = ("macos", "windows")


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


def entries(path):
    """The entries of a changelog, newest first, as (package, version, date, text)."""
    parts = re.split(r"^## (?:(nexaccess-[a-z-]+) )?([\d.]+) (?:- |\()([^)\n]+)\)?\n", read(path), flags=re.M)
    return list(zip(parts[1::4], parts[2::4], parts[3::4], (text.strip() for text in parts[4::4])))


def number(version):
    return tuple(int(part) for part in version.split("."))


def check(tag):
    problems = []
    versions = {}
    for manifest in sorted(ROOT.glob("crates/*/Cargo.toml")):
        text = manifest.read_text(encoding="utf-8")
        name = re.search(r'^name = "(.+)"', text, re.M)[1]
        versions[name] = re.search(r'^version = "(.+)"', text, re.M)[1]
        if manifest.parent.name not in WITH_OWN_DOCUMENTS:
            for document in ("CHANGELOG.md", "NOTICE.md"):
                if (manifest.parent / document).read_bytes() != (ROOT / document).read_bytes():
                    problems.append(f"crates/{manifest.parent.name}/{document} is not a copy of {document}")

    package, version, date, text = entries("CHANGELOG.md")[0]
    released = re.fullmatch(r"\d{4}-\d\d-\d\d", date)
    if not released and date != "unreleased":
        problems.append(f"CHANGELOG.md: {version} has neither a date nor 'unreleased', but '{date}'")
    # An entry without a name is of the adapter with that version.
    if version not in [versions.get(name) for name in ([package] if package else ADAPTERS)]:
        problems.append(f"CHANGELOG.md: {version} is not the version of {package or 'an adapter'}")
    for name, said in re.findall(r"`(nexaccess-[a-z-]+)`\s+(\d+\.\d+\.\d+)", text.split("\n###")[0]):
        if versions.get(name) != said:
            problems.append(f"CHANGELOG.md: {name} {said} should be {versions.get(name)}")
    for system in WITH_OWN_DOCUMENTS:
        said, wanted = entries(f"crates/{system}/CHANGELOG.md")[0][1], versions[f"nexaccess-{system}"]
        if said != wanted:
            problems.append(f"crates/{system}/CHANGELOG.md: {said} should be {wanted}")

    for readme in ["README.md", *(f"crates/{p.parent.name}/README.md" for p in ROOT.glob("crates/*/README.md"))]:
        text = read(readme)
        for shim, said in re.findall(r'^accesskit_(\w+) = .*tag = "(.+?)"', text, re.M):
            name = f"nexaccess-{shim}"
            wanted = f"{name}-v{versions[name]}"
            # Until a version is out, the READMEs show the one before it.
            if said != wanted and (released or package or version != versions[name] or not said.startswith(f"{name}-v")):
                problems.append(f"{readme}: the tag {said} should be {wanted}")
        for pattern in (
            r'^(nexaccess-[a-z-]+) = "([\d.]+)"',
            r'package = "(nexaccess-[a-z-]+)", version = "([\d.]+)"',
            r"`(nexaccess-[a-z-]+)`\s+(\d+\.[\d.]*\d)",
            r'`(nexaccess-[a-z-]+)` dependency from `path`\s+to `"([\d.]+)"`',
        ):
            for name, said in re.findall(pattern, text, re.M):
                if f"{versions.get(name)}.".startswith(f"{said}."):
                    continue
                problems.append(f"{readme}: {name} {said} should be {versions.get(name)}")

    if tag:
        name, _, tagged = tag.rpartition("-v")
        if tagged != versions.get(name):
            names = ", ".join(f"{name}-v{version}" for name, version in versions.items())
            problems.append(f"the tag is {tag}, but should be one of {names}")
        else:
            if not released:
                problems.append(f"CHANGELOG.md: {version} has no date")
            tags = subprocess.run(["git", "tag"], cwd=ROOT, check=True, capture_output=True, text=True)
            for other in tags.stdout.split():
                number_of_other = re.fullmatch(rf"{name}-v(\d+\.\d+\.\d+)", other)
                if number_of_other and other != tag and number(tagged) <= number(number_of_other[1]):
                    problems.append(f"{tag} is not higher than {other}, which is out already")

    for problem in problems:
        print(f"::error::{problem}")
    return bool(problems)


if sys.argv[1:2] == ["check"] and len(sys.argv) <= 3:
    sys.exit(check(sys.argv[2] if len(sys.argv) == 3 else None))
else:
    sys.exit(__doc__)
