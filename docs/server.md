# Ralphy on a server

A script can install Ralphy on a new Linux server and start its daemon with no question asked.
You choose how you open the server afterwards:

| | Through SSH | By a domain |
| --- | --- | --- |
| You open it in | the ADE of your own computer | any browser |
| Open ports | 22 | 22, 80 and 443 |
| Who can enter | who has your SSH key | who has a code from your authenticator app |
| You also need | Ralphy on your computer | a domain and a proxy that serves https |

Through SSH is the simpler way, and it shows the fewest things to the internet. In both ways the
daemon listens on `127.0.0.1` only.

## What you need

- A Linux server (x64 or ARM64) with systemd, for example Ubuntu 24.04.
- One normal account on it. The examples use `ubuntu`. Use the account your image already has,
  and do not create a second one: with two accounts, Ralphy treats the server as shared. When
  the image has only `root`, create one account and use it.

## Through SSH

Save this as `ralphy.yaml`:

```yaml
#cloud-config
packages: [curl, git, python3]
runcmd:
  - loginctl enable-linger ubuntu
  - runuser -l ubuntu -c 'curl -fsSL https://raw.githubusercontent.com/paulocorcino/ralphy/main/assets/install/install.sh | RALPHY_DAEMON=1 sh'
```

Give it to the server as its user data ([below](#opentofu-and-terraform)), and open only the SSH
port in the firewall. When the server is up:

1. Sign in over SSH once. Install your coding-agent CLI and `gh`, and log in to both.
2. On your own computer, run `ralphy host add ubuntu@<address>`. The server shows in your ADE.

## By a domain

A proxy on the server serves https and passes each request to the daemon. This example uses
Caddy, which gets the certificate by itself. Point the domain at the server first, and replace
`ralphy.example.com`:

```yaml
#cloud-config
packages: [curl, git, python3, caddy]
runcmd:
  - loginctl enable-linger ubuntu
  - runuser -l ubuntu -c 'curl -fsSL https://raw.githubusercontent.com/paulocorcino/ralphy/main/assets/install/install.sh | RALPHY_DAEMON=1 RALPHY_ALLOWED_HOST=ralphy.example.com sh'
  - printf 'ralphy.example.com {\n  reverse_proxy 127.0.0.1:7257\n}\n' > /etc/caddy/Caddyfile
  - systemctl reload caddy
```

Until you finish the setup, the domain shows only a page that asks for the setup code. When the
server is up:

1. Sign in over SSH and run `ralphy daemon status`. It prints the setup link.
2. Open the link in your browser. In the Security step, add the authenticator app.
3. In the same SSH session, install your coding-agent CLI and `gh`, and log in to both.

From then on, every browser logs in with a code from the app.

- **The login stays on.** While the server has a public name, Ralphy does not let you turn the
  login off or remove the authenticator app. You can replace the app with a new one.
- **Another proxy works too.** It must run on the server, serve https, support WebSocket, and
  pass on the `Host` header and `X-Forwarded-Proto`.
- **Limit who reaches the domain when you can.** The limit on wrong codes is one for the whole
  daemon, so a stranger who keeps sending wrong codes makes you wait too. A rule in the proxy or
  the firewall, for example only your network, stops that.

## OpenTofu and Terraform

Most providers take the file in the `user_data` of the server. For example, on Hetzner Cloud:

```hcl
resource "hcloud_server" "ralphy" {
  name        = "ralphy"
  image       = "ubuntu-24.04"
  server_type = "cx22" # a type your location offers
  user_data   = file("${path.module}/ralphy.yaml")
}
```

Images of some providers, Hetzner Cloud included, have only `root`. Add the account to the top of
`ralphy.yaml`, with your public SSH key:

```yaml
users:
  - name: ubuntu
    shell: /bin/bash
    sudo: ALL=(ALL) NOPASSWD:ALL
    ssh_authorized_keys: [ssh-ed25519 AAAA... you@example.com]
```

**Put no token or password in the user data.** OpenTofu and Terraform can keep it in their state
file, and the server can read it from its metadata. Neither way above needs a secret there.

## The settings of the script

Write them before `sh`, as in the examples:

| Setting | What it does |
| --- | --- |
| `RALPHY_DAEMON=1` | starts the daemon now and each time the server starts |
| `RALPHY_ALLOWED_HOST=<name>` | keeps the domain of your proxy, and requires a login |
| `RALPHY_VERSION=<tag>` | installs that release, not the newest |

## Change a server that already runs Ralphy

```bash
ralphy daemon install --allowed-host ralphy.example.com   # open it by this domain
ralphy daemon install --no-allowed-host                   # remove the domain; the login stays on
ralphy daemon restart                                     # apply the change; open consoles close
```

The names you give replace the stored ones. When the setup is finished and there is no
authenticator app yet, Ralphy asks you to run `ralphy daemon setup` first.

To use a domain and `ralphy host add` on the same server, finish the setup first.

## When something does not work

- **The daemon did not start.** Read `/var/log/cloud-init-output.log`, then, as the account,
  `journalctl --user -u ralphy-daemon`.
- **The domain answers 403.** The daemon does not know the name, or it was not restarted after
  you added it.
- **The domain answers 502.** The proxy runs and the daemon does not, or the daemon uses another
  port. `ralphy daemon status` prints its address.
- **You lost the authenticator app.** Sign in over SSH, run `ralphy daemon stop`, delete
  `~/.ralphy/daemon-totp`, run `ralphy daemon setup`, then
  `systemctl --user start ralphy-daemon`.
