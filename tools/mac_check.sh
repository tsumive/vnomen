#!/bin/bash
# Checks what a Mac user does and no unit test covers, on the real vNomen.app:
#   tools/mac_check.sh <vNomen.app> <folder for pictures>
# A file opened through macOS arrives (also in a running program), Quit ends the
# program, and Quit with unsaved changes does not. Run it on a CI machine: it
# starts and stops vNomen and writes its settings.
set -u
app=$(cd "$1" && pwd)
mkdir -p "$2"; shots=$(cd "$2" && pwd)
root=$(cd "$(dirname "$0")/.." && pwd)
settings="$HOME/Library/Application Support/vNomen/settings.json"
failed=0

within() { # seconds, then a command: true as soon as it succeeds
  local n=$(($1 * 2)); shift
  for _ in $(seq $n); do "$@" > /dev/null 2>&1 && return 0; sleep 0.5; done
  return 1
}
result() { if [ "$1" = 0 ]; then echo "ok      $2"; else echo "FAILED  $2"; failed=1; fi; }
running() { pgrep -f "$app/Contents/MacOS/vnomen$"; }
stopped() { ! running; }
opened() { grep -q "$1" "$settings"; }
picture() { screencapture -x "$shots/$1.png" || echo "no picture of $1"; }
quit() { perl -e 'alarm 15; exec @ARGV' osascript -e "tell application \"$app\" to quit"; }

open -a "$app" "$root/examples/beam.vnomen"
within 30 opened 'beam.vnomen'; result $? "a file starts vNomen and opens"
open -a "$app" "$root/examples/rc_column_aci.vnomen"
within 15 opened 'rc_column_aci.vnomen'; result $? "a file opens in the running vNomen"
sleep 2; picture opened
quit; within 10 stopped; result $? "Quit ends the program"

# a text script opens as a new worksheet that was never saved
work=$(mktemp -d); echo 'a := 1' > "$work/script.txt"
open -a "$app" "$work/script.txt"
within 30 opened 'script.txt'; result $? "a text script opens"
sleep 2; quit; sleep 3
running > /dev/null; result $? "Quit with unsaved changes keeps vNomen open"
picture unsaved
pkill -f "$app/Contents/MacOS/vnomen$"
ls "$HOME/Library/Application Support/vNomen/crashes" 2>/dev/null && { cat "$HOME/Library/Application Support/vNomen/crashes/"*.txt; failed=1; }
exit $failed
