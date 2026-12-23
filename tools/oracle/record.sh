#!/bin/bash
# Record what the real GW-BASIC 3.23 shows for tests/sessions/*.in, or for the ones named.
# With SET=files it does tests/files, and keeps the files that 3.23 writes in NAME.d.
# usage: [SET=files] record.sh [name...]     Needs tools/oracle/dos/gwkeys to work.
cd "$(dirname "$0")/../../tests/${SET:=sessions}" || exit 1; export SET
[ $# = 0 ] && set -- $(ls *.in | sed 's/\.in$//')
one() {
  d=$(mktemp -d)
  T=60 ../../tools/oracle/dos/gwkeys "$1.in" "$d" > "$d/shown"
  tail -1 "$d/shown" | grep -aq '^SYSTEM' || { echo "$1: did not finish" >&2; rm -rf "$d"; return 1; }
  # Without the banner (3 lines) and the closing SYSTEM
  sed '1,3d;$d' "$d/shown" > "$1.out"; if [ "$SET" = files ]; then
    rm -rf "$1.d"; mkdir "$1.d"
    (cd "$d" && rm -f KEYS.TXT OUT.TXT SCREEN.BIN db.conf dosbox.log shown)
    find "$d" -maxdepth 1 -type f -exec cp {} "$1.d/" \;
  fi
  echo "$1: $(wc -l < "$1.out") lines"; rm -rf "$d"
}
export -f one
printf '%s\n' "$@" | xargs -P 4 -I{} bash -c 'one {}'
