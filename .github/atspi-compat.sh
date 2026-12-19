#!/usr/bin/env bash
# Builds the examples of atspi, unchanged, with nexaccess-atspi in its place, as
# crates/atspi/README.md says it can be used. Takes the directory to work in.
set -euo pipefail

# main of 2026-12-18
commit=18756cf
repository=$(cd "$(dirname "$0")/.." && pwd)
directory=$1

git clone --quiet https://github.com/odilia-app/atspi "$directory/atspi"
git -C "$directory/atspi" checkout --quiet "$commit"
mkdir -p "$directory/user/src"
cp -r "$directory/atspi/atspi/examples" "$directory/user/"
touch "$directory/user/src/lib.rs"
cat >"$directory/user/Cargo.toml" <<EOF
[package]
name = "user"
version = "0.0.0"
edition = "2021"

[dependencies]
atspi = { package = "nexaccess-atspi", path = "$repository/crates/atspi", features = ["tokio"] }
atspi-connection = { package = "nexaccess-atspi-connection", path = "$repository/crates/atspi-connection" }
atspi-proxies = { package = "nexaccess-atspi-proxies", path = "$repository/crates/atspi-proxies" }
EOF
cd "$directory/user"
cargo add --quiet zbus@6 --no-default-features
cargo add --quiet futures@0.3 futures-lite@2 smol-macros@0.1 tokio-stream@0.1
cargo add --quiet tokio@1 --features macros,rt-multi-thread
cargo check --examples
