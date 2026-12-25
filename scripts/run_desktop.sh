#!/usr/bin/env bash
set -euo pipefail
ROOT="$(realpath "$(dirname "${BASH_SOURCE[0]}")/..")"
BINARY="$ROOT/target/debug/weka-desktop"
if [[ ! -x "$BINARY" ]]; then
  printf '%s\n' "Le binaire natif n'est pas construit. Voir docs/user-guide/desktop.md."
  exit 1
fi
exec "$BINARY" "$@"
