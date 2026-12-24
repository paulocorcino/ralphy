#!/bin/sh
# Throwaway lab checks for the root-owned key handed to the service in /run.
S=/home/r1/.ralphy/secret.sealed
echo "## service: $(systemctl is-active fake-ralphy.service)"
echo "## log:"; cat /home/r1/.ralphy/log
echo "## key in /run: $(stat -c '%U %a' /run/ralphy/seal.key 2>&1); fs: $(stat -f -c %T /run/ralphy)"
echo "## secret in clear in the sealed file: $(grep -c secret-value $S) (0 = no)"
echo "## r1 reads /etc key:"; runuser -u r1 -- cat /etc/ralphy/r1.key >/dev/null 2>&1; echo "rc=$? (non-zero = denied)"
echo "## r2 reads /run key:"; runuser -u r2 -- cat /run/ralphy/seal.key >/dev/null 2>&1; echo "rc=$?"
echo "## r1 outside the service reads /run key (same user, expected limit):"
runuser -u r1 -- cat /run/ralphy/seal.key >/dev/null 2>&1; echo "rc=$?"
echo "## copy of ~/.ralphy opened with another machine's key:"
head -c 32 /dev/urandom | base64 > /tmp/other.key
openssl enc -d -aes-256-cbc -pbkdf2 -pass file:/tmp/other.key -in $S >/dev/null 2>&1; echo "rc=$? (non-zero = fails)"
echo "## stop the service:"; systemctl stop fake-ralphy.service
echo "key in /run after stop: $(ls /run/ralphy/seal.key 2>&1)"
systemctl start fake-ralphy.service; sleep 2; echo "restarted: $(systemctl is-active fake-ralphy.service)"
