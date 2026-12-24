#!/bin/sh
# Runs as root in WSL: replays the interop test inside the WSL daemon's namespaces,
# as its user, with only the daemon's own environment (no WSL_INTEROP).
# usage: wsl-daemon-ns.sh <pwsh path as /mnt/c/...> <windows temp dir as C:\...> <dpapi.ps1 as C:\...>
HERE=$(dirname "$0")
D=$(ps -eo pid,args | awk '/ralphy daemon --port 7357/ && !/awk/ {print $1; exit}')
echo "daemon pid=$D"
[ -n "$D" ] || { ps -eo pid,user,args | grep -i 'ralphy daemon' | head -3; exit 1; }
U=$(stat -c %u "/proc/$D")
H=$(getent passwd "$U" | cut -d: -f6)
echo "daemon env has WSL_INTEROP: $(tr '\0' '\n' < "/proc/$D/environ" | grep -c '^WSL_INTEROP=')"
ENVV=$(tr '\0' '\n' < "/proc/$D/environ" | grep -E '^(PATH|HOME|USER|LANG|XDG_RUNTIME_DIR)=' | tr '\n' ' ')
tr -d '\r' < "$HERE/wsl-interop.sh" > "$H/.wsl-interop-ns.sh"
chmod 644 "$H/.wsl-interop-ns.sh"
# shellcheck disable=SC2086
nsenter -t "$D" -m -u -i -p -- setpriv --reuid="$U" --regid="$U" --init-groups \
  env -i $ENVV sh "$H/.wsl-interop-ns.sh" "$1" "$2" "$3" 2>&1
rm -f "$H/.wsl-interop-ns.sh"
