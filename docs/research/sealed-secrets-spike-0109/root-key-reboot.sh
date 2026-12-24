#!/bin/sh
sleep 6
echo "service after reboot: $(systemctl is-active fake-ralphy.service)"
cat /home/r1/.ralphy/log
echo "key in /run: $(stat -c '%U %a' /run/ralphy/seal.key 2>&1)"
