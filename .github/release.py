"""Keeps the versions in the documents right, and writes the notes of a GitHub release.

release.py check          the documents agree with each other and with every Cargo.toml
release.py check v0.6.0   and they are ready to be released under this tag
release.py notes v0.6.0   the entry of that version in CHANGELOG.md, for GitHub
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
URL = "https://github.com/thirawat27/nexaccess"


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

    (version, date, text), (previous, _, _) = entries("CHANGELOG.md")[:2]
    released = re.fullmatch(r"\d{4}-\d\d-\d\d", date)
    if not released and date != "unreleased":
        problems.append(f"CHANGELOG.md: {version} has neither a date nor 'unreleased', but '{date}'")
    if version not in (versions["nexaccess-unix"], versions["nexaccess-macos"]):
        problems.append(f"CHANGELOG.md: {version} is the version of neither adapter")
    for name, said in re.findall(r"`(nexaccess-[a-z-]+)`\s+(\d+\.\d+\.\d+)", text.split("\n###")[0]):
        if versions.get(name) != said:
            problems.append(f"CHANGELOG.md: {name} {said} should be {versions.get(name)}")
    macos = entries("crates/macos/CHANGELOG.md")[0][0]
    if macos != versions["nexaccess-macos"]:
        problems.append(f"crates/macos/CHANGELOG.md: {macos} should be {versions['nexaccess-macos']}")

    # Until a version is out, the READMEs show the one before it.
    wanted_tag = f"v{version if released else previous}"
    for readme in ["README.md", *(f"crates/{p.parent.name}/README.md" for p in ROOT.glob("crates/*/README.md"))]:
        text = read(readme)
        for said in re.findall(r'tag = "(.+?)"', text):
            if said != wanted_tag:
                problems.append(f"{readme}: the tag {said} should be {wanted_tag}")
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
        if not released:
            problems.append(f"CHANGELOG.md: {version} has no date")
        if tag != f"v{version}":
            problems.append(f"the tag is {tag}, but the newest entry of CHANGELOG.md is {version}")
        tags = subprocess.run(["git", "tag"], cwd=ROOT, check=True, capture_output=True, text=True)
        earlier = [t for t in tags.stdout.split() if re.fullmatch(r"v\d+\.\d+\.\d+", t) and t != tag]
        highest = max(earlier, key=lambda t: number(t[1:]), default="v0.0.0")
        if number(version) <= number(highest[1:]):
            problems.append(f"{version} is not higher than {highest}, which is out already")

    for problem in problems:
        print(f"::error::{problem}")
    return bool(problems)


def unwrap(text):
    """GitHub shows every line break of a release, so join the lines of a paragraph."""
    lines, code = [], False
    for line in text.split("\n"):
        before = lines[-1] if lines else ""
        fence = line.startswith("```")
        if not (code or fence) and line and before and not line.startswith(("- ", "#")) and not before.startswith(("#", "```")):
            lines[-1] += f" {line.strip()}"
        else:
            lines.append(line)
        code ^= fence
    return "\n".join(lines)


def notes(tag):
    changelog = entries("CHANGELOG.md")
    index = [version for version, _, _ in changelog].index(tag[1:])
    text = changelog[index][2]
    if "(crates/macos/CHANGELOG.md)" in text:
        text += "\n\n" + next(t for version, _, t in entries("crates/macos/CHANGELOG.md") if version == tag[1:])
    text = unwrap(text).replace("](crates/", f"]({URL}/blob/{tag}/crates/")
    # A bare number would be one of this repository.
    text = re.sub(r"\batspi #(\d+)", r"odilia-app/atspi#\1", text)
    text = re.sub(r"\bAccessKit #(\d+)", r"AccessKit/accesskit#\1", text)
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    print(text)
    if index + 1 < len(changelog):
        print(f"\n**Full changelog**: {URL}/compare/v{changelog[index + 1][0]}...{tag}")


if sys.argv[1:2] == ["check"] and len(sys.argv) <= 3:
    sys.exit(check(sys.argv[2] if len(sys.argv) == 3 else None))
elif sys.argv[1:2] == ["notes"] and len(sys.argv) == 3:
    notes(sys.argv[2])
else:
    sys.exit(__doc__)
