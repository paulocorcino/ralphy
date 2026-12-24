#!/bin/sh
# Throwaway lab: a root-owned key handed to a user service in /run (systemd 245 features only).
set -e
echo "## env: $(systemctl --version | head -1); $(openssl version)"
id r1 >/dev/null 2>&1 || useradd -m r1
id r2 >/dev/null 2>&1 || useradd -m r2
mkdir -p /etc/ralphy
[ -f /etc/ralphy/r1.key ] || head -c 32 /dev/urandom | base64 > /etc/ralphy/r1.key
chown root:root /etc/ralphy/r1.key; chmod 0400 /etc/ralphy/r1.key

cat > /usr/local/bin/fake-daemon.sh <<'EOF'
#!/bin/sh
# Stands in for the daemon: seals a secret on first run, opens it on every later run.
K=/run/ralphy/seal.key
S=$HOME/.ralphy/secret.sealed
mkdir -p "$HOME/.ralphy"
if [ ! -f "$S" ]; then
  printf secret-value | openssl enc -aes-256-cbc -pbkdf2 -salt -pass "file:$K" -out "$S"
  echo "$(date +%T) sealed" >> "$HOME/.ralphy/log"
fi
if V=$(openssl enc -d -aes-256-cbc -pbkdf2 -pass "file:$K" -in "$S" 2>/dev/null); then
  echo "$(date +%T) opened: $V" >> "$HOME/.ralphy/log"
else
  echo "$(date +%T) open FAILED" >> "$HOME/.ralphy/log"
fi
exec sleep infinity
EOF
chmod 0755 /usr/local/bin/fake-daemon.sh

cat > /etc/systemd/system/fake-ralphy.service <<'EOF'
[Unit]
Description=Lab stand-in for the Ralphy daemon
[Service]
User=r1
Environment=HOME=/home/r1
RuntimeDirectory=ralphy
RuntimeDirectoryMode=0700
ExecStartPre=+/usr/bin/install -m 0400 -o r1 -g r1 /etc/ralphy/r1.key /run/ralphy/seal.key
ExecStart=/usr/local/bin/fake-daemon.sh
[Install]
WantedBy=multi-user.target
EOF
systemctl daemon-reload
systemctl enable --now fake-ralphy.service
sleep 2
echo "## state: $(systemctl is-active fake-ralphy.service)"
