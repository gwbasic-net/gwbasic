#!/bin/bash
# Record what the real GW-BASIC 3.23 shows for tests/sessions/*.in, or for the ones named.
# usage: record.sh [name...]     Needs tools/oracle/dos/gwkeys to work.
cd "$(dirname "$0")/../../tests/sessions" || exit 1
[ $# = 0 ] && set -- $(ls *.in | sed 's/\.in$//')
one() {
  d=$(mktemp -d)
  T=60 ../../tools/oracle/dos/gwkeys "$1.in" "$d" > "$d/shown"
  tail -1 "$d/shown" | grep -aq '^SYSTEM' || { echo "$1: did not finish" >&2; rm -rf "$d"; return 1; }
  # Without the banner (3 lines) and the closing SYSTEM
  sed '1,3d;$d' "$d/shown" > "$1.out"; echo "$1: $(wc -l < "$1.out") lines"; rm -rf "$d"
}
export -f one
printf '%s\n' "$@" | xargs -P 4 -I{} bash -c 'one {}'
