#!/bin/sh
set -eu
cd "$(dirname "$0")"
if test -x "$PWD/.local/cargo/bin/cargo"; then
  export CARGO_HOME="$PWD/.local/cargo" RUSTUP_HOME="$PWD/.local/rustup"
  export PATH="$CARGO_HOME/bin:$PATH"
fi
case "${1:-dev}" in
  dev)
    cargo build -p hummingbird-bridge
    exec node_modules/.bin/tauri dev ;;
  package)
    cargo build -p hummingbird-bridge
    triple=$(rustc -vV | sed -n 's/^host: //p')
    mkdir -p src-tauri/binaries
    cp target/debug/hummingbird-bridge "src-tauri/binaries/hummingbird-bridge-$triple"
    exec node_modules/.bin/tauri build --debug --bundles app --config '{"bundle":{"externalBin":["binaries/hummingbird-bridge"]}}' ;;
  ui)
    shift
    exec node_modules/.bin/vitest run "$@" ;;
  verify)
    exec cargo test -p hummingbird-bridge --test bundle -- --ignored ;;
  test)
    cargo test --workspace
    exec node_modules/.bin/vitest run ;;
  *) echo "usage: $0 [dev|package|ui|test|verify]" >&2; exit 2 ;;
esac
