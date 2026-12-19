"""Keeps the versions in the documents right.

release.py check                        they agree with each other and with every Cargo.toml
release.py check nexaccess-unix-v0.6.0  and they are ready for the release of this tag
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ADAPTERS = ("nexaccess-unix", "nexaccess-macos")


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


def entries(path):
    """The entries of a changelog, newest first, as (version, date, text)."""
    parts = re.split(r"^## ([\d.]+) (?:- |\()([^)\n]+)\)?\n", read(path), flags=re.M)
    return list(zip(parts[1::3], parts[2::3], (text.strip() for text in parts[3::3])))


def number(version):
    return tuple(int(part) for part in version.split("."))


def check(tag):
    problems = []
    versions = {}
    for manifest in sorted(ROOT.glob("crates/*/Cargo.toml")):
        text = manifest.read_text(encoding="utf-8")
        name = re.search(r'^name = "(.+)"', text, re.M)[1]
        versions[name] = re.search(r'^version = "(.+)"', text, re.M)[1]
        # nexaccess-macos has its own.
        if name != "nexaccess-macos":
            for document in ("CHANGELOG.md", "NOTICE.md"):
                if (manifest.parent / document).read_bytes() != (ROOT / document).read_bytes():
                    problems.append(f"crates/{manifest.parent.name}/{document} is not a copy of {document}")

    version, date, text = entries("CHANGELOG.md")[0]
    released = re.fullmatch(r"\d{4}-\d\d-\d\d", date)
    if not released and date != "unreleased":
        problems.append(f"CHANGELOG.md: {version} has neither a date nor 'unreleased', but '{date}'")
    if version not in [versions[name] for name in ADAPTERS]:
        problems.append(f"CHANGELOG.md: {version} is the version of neither adapter")
    for name, said in re.findall(r"`(nexaccess-[a-z-]+)`\s+(\d+\.\d+\.\d+)", text.split("\n###")[0]):
        if versions.get(name) != said:
            problems.append(f"CHANGELOG.md: {name} {said} should be {versions.get(name)}")
    macos = entries("crates/macos/CHANGELOG.md")[0][0]
    if macos != versions["nexaccess-macos"]:
        problems.append(f"crates/macos/CHANGELOG.md: {macos} should be {versions['nexaccess-macos']}")

    for readme in ["README.md", *(f"crates/{p.parent.name}/README.md" for p in ROOT.glob("crates/*/README.md"))]:
        text = read(readme)
        for shim, said in re.findall(r'^accesskit_(\w+) = .*tag = "(.+?)"', text, re.M):
            name = f"nexaccess-{shim}"
            wanted = f"{name}-v{versions[name]}"
            # Until a version is out, the READMEs show the one before it.
            if said != wanted and (released or version != versions[name] or not said.startswith(f"{name}-v")):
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
        if name not in ADAPTERS or tagged != versions[name]:
            names = " or ".join(f"{name}-v{versions[name]}" for name in ADAPTERS)
            problems.append(f"the tag is {tag}, but should be {names}")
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
