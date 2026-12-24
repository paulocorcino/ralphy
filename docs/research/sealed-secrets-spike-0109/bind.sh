#!/bin/sh
# Throwaway: seal/open a secret with a key bound to this machine, no root.
# Key material = machine-id + root filesystem UUID + uid; KDF = openssl pbkdf2 with a salt.
# usage: bind.sh seal|open [machine-id-override] [fs-uuid-override]
MID=${2:-$(cat /etc/machine-id)}
FSU=${3:-$(findmnt -no UUID /)}
export BIND_KEY="$MID:$FSU:$(id -u)"
S=$HOME/.ralphy/secret.bound
case "$1" in
  seal)
    mkdir -p "$HOME/.ralphy"; chmod 700 "$HOME/.ralphy"
    printf secret-value | openssl enc -aes-256-cbc -pbkdf2 -iter 200000 -salt \
      -pass env:BIND_KEY -out "$S" && chmod 600 "$S" && echo "seal ok"
    ;;
  open)
    if V=$(openssl enc -d -aes-256-cbc -pbkdf2 -iter 200000 -pass env:BIND_KEY -in "$S" 2>/dev/null)
    then echo "open ok: $V"; else echo "open FAILED"; fi
    ;;
esac
