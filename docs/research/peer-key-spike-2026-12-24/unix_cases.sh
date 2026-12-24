#!/bin/sh
# Throwaway: run OpenSSH against the test sshd in the shapes the daemon could use.
# usage: unix_cases.sh <dir with enc_key, plain_key, passphrase, known_hosts>
D=$1
LOG=$D/askpass.log
cat > "$D/askpass.sh" <<EOF
#!/bin/sh
echo "askpass.sh called: \$1" >> "$LOG"
cat "$D/passphrase"
EOF
chmod 700 "$D/askpass.sh"; chmod 600 "$D/enc_key" "$D/plain_key"
NOTTY=""; command -v setsid >/dev/null && NOTTY="setsid -w"
echo "client: $(ssh -V 2>&1); tty now: $(tty 2>&1); setsid: ${NOTTY:-none}"
base() { # key batch
  echo ssh -F /dev/null -p 2299 -o BatchMode="$2" -o StrictHostKeyChecking=yes \
    -o UserKnownHostsFile="$D/known_hosts" -o PreferredAuthentications=publickey \
    -o NumberOfPasswordPrompts=1 -o ConnectTimeout=10 -o IdentitiesOnly=yes \
    -o IdentityAgent=none -i "$D/$1"
}
run() { # name, then env assignments and the command
  name=$1; shift; rm -f "$LOG"
  out=$(env -u SSH_ASKPASS -u SSH_ASKPASS_REQUIRE -u DISPLAY -u SSH_AUTH_SOCK "$@" \
    </dev/null 2>&1 | tr '\n' ' '); rc=$?
  echo "$name"; echo "  out=$out"
  if [ -f "$LOG" ]; then echo "  askpass: $(tr '\n' ' ' < "$LOG")"; else echo "  askpass: not called"; fi
}
A="SSH_ASKPASS=$D/askpass.sh"
run "U1 plain key, BatchMode=yes" $NOTTY $(base plain_key yes) user@127.0.0.1 echo connected
run "U2 encrypted, BatchMode=yes, askpass + force" $A SSH_ASKPASS_REQUIRE=force $NOTTY $(base enc_key yes) user@127.0.0.1 echo connected
run "U3 encrypted, BatchMode=no, askpass + force, no tty" $A SSH_ASKPASS_REQUIRE=force $NOTTY $(base enc_key no) user@127.0.0.1 echo connected
printf wrong-pass > "$D/passphrase"
run "U4 = U3, wrong passphrase" $A SSH_ASKPASS_REQUIRE=force $NOTTY $(base enc_key no) user@127.0.0.1 echo connected
printf spike-pass-1 > "$D/passphrase"
run "U5 encrypted, BatchMode=no, askpass, no REQUIRE, no DISPLAY" $A $NOTTY $(base enc_key no) user@127.0.0.1 echo connected
run "U6 encrypted, BatchMode=no, askpass, no REQUIRE, DISPLAY=:0 (the pre-8.4 way)" $A DISPLAY=:0 $NOTTY $(base enc_key no) user@127.0.0.1 echo connected
# U7: a private agent, the key added from stdin (as a daemon that opened a sealed key would)
eval "$(ssh-agent -s -a "$D/agent.sock")" >/dev/null
echo "U7 private agent at $D/agent.sock (pid $SSH_AGENT_PID)"
echo "  ssh-add from stdin: $(ssh-add - < "$D/plain_key" 2>&1 | tr '\n' ' ')"
out=$(env -u SSH_AUTH_SOCK $(base plain_key.pub yes | sed "s#IdentityAgent=none#IdentityAgent=$D/agent.sock#") user@127.0.0.1 echo connected </dev/null 2>&1 | tr '\n' ' ')
echo "  ssh BatchMode=yes, IdentityAgent=socket, only the public half on disk: $out"
ssh-agent -k >/dev/null 2>&1
# U8: the key on a file descriptor, no key file on disk
out=$(env -u SSH_AUTH_SOCK $(base plain_key yes | sed "s#-i $D/plain_key#-i /dev/fd/3#") user@127.0.0.1 echo connected 3<"$D/plain_key" </dev/null 2>&1 | tr '\n' ' ')
echo "U8 -i /dev/fd/3 from a pipe of the key file"; echo "  out=$out"
out=$(cat "$D/plain_key" | env -u SSH_AUTH_SOCK sh -c "$(base plain_key yes | sed "s#-i $D/plain_key#-i /dev/fd/0#") user@127.0.0.1 echo connected" 2>&1 | tr '\n' ' ')
echo "U9 -i /dev/stdin from a real pipe"; echo "  out=$out"
