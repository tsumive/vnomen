#!/usr/bin/env bash
# All checks of one build, side by side: format, clippy, and the tests of the
# engine, the app and the CLI. Tests are compiled once first, so the three runs
# do not wait for each other. Usage: tools/test.sh [target folder]
cd "$(dirname "$0")/.." || exit 1
target=${1:-target/shot}
out=$(mktemp -d)
cargo test --workspace --no-run --target-dir "$target" >"$out/build" 2>&1 || { grep -E "^(error|warning)" -A12 "$out/build"; exit 1; }
run() { local name=$1; shift; "$@" >"$out/$name" 2>&1; echo $? >"$out/$name.code"; }
run fmt cargo fmt --all --check &
run clippy cargo clippy --workspace --all-targets --target-dir "$target-clippy" -- -D warnings &
for p in engine app cli; do run "$p" cargo test -p "$p" --target-dir "$target" & done
wait
bad=0
for n in fmt clippy engine app cli; do
  if [ "$(cat "$out/$n.code")" = 0 ]; then
    echo "$n ok  $(grep -h 'test result' "$out/$n" | grep -o '[0-9]* passed' | paste -sd+ -)"
  else
    bad=1; echo "== $n FAILED"; tail -60 "$out/$n"
  fi
done
exit $bad
