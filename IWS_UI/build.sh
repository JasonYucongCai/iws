#!/usr/bin/env bash
# Configure, build and test the C++ IWS UI (TECH 5.6).
# Usage: ./build.sh [--preset linux-gcc-debug] [--target t] [--test] [--clean] [--run] [-- <args>]
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
preset="linux-gcc-debug"
target="all"
test=0
clean=0
run=0
reconfigure=0
run_args=()

while [[ $# -gt 0 ]]; do
  case "$1" in
    --preset) preset="$2"; shift 2 ;;
    --target) target="$2"; shift 2 ;;
    --test) test=1; shift ;;
    --clean) clean=1; shift ;;
    --run) run=1; shift ;;
    --reconfigure) reconfigure=1; shift ;;
    --) shift; run_args=("$@"); break ;;
    *) echo "unknown option: $1" >&2; exit 1 ;;
  esac
done

build_dir="$root/build/$preset"
if [[ "$clean" == "1" && -d "$build_dir" ]]; then rm -rf "$build_dir"; fi

cd "$root"
if [[ "$reconfigure" == "1" || ! -f "$build_dir/build.ninja" ]]; then
  cmake --preset "$preset"
fi
cmake --build --preset "$preset" --target "$target"
if [[ "$test" == "1" ]]; then
  cmake --build --preset "$preset"
  ctest --preset "$preset" --output-on-failure
fi

for d in imgui sdl glfw; do
  if [[ -d "$root/_source/$d/.git" ]]; then
    if [[ -n "$(git -C "$root/_source/$d" status --porcelain)" ]]; then
      echo "warning: _source/$d has local changes (must stay clean)." >&2
    fi
  fi
done

if [[ "$run" == "1" ]]; then
  exec "$build_dir/bin/iws_ui_core" "${run_args[@]}"
fi
