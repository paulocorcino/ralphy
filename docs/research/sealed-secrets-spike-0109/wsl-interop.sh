#!/bin/sh
# Runs inside WSL: asks Windows DPAPI (through interop) to open the blob made on the Windows side.
# usage: wsl-interop.sh <pwsh path as /mnt/c/...> <windows temp dir as C:\...> <dpapi.ps1 as C:\...>
PWSH="$1"
WINDIR="$2"
SCRIPT="$3"
echo "context: user=$(id -un) cgroup=$(head -1 /proc/self/cgroup) WSL_INTEROP=${WSL_INTEROP:-unset}"
"$PWSH" -NoProfile -File "$SCRIPT" unprotect "$WINDIR" 2>&1
echo "rc=$?"
