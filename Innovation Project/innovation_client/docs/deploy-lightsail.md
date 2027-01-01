# Deploying to AWS Lightsail (Ubuntu) with Caddy

> **Clean before committing to git.** Deploy scripts and these directions must contain no real hostnames, IP
> addresses, key file names, login names, passwords or tokens. Use placeholders such as `waterwatch.example.com`.
> Real values go only in `deploy/deploy.config.psd1`, which is git-ignored. Check `git diff --staged` before every commit.

Internet → **Caddy** (HTTPS + password login) → **waterwatch** (port 8080, localhost only).
`/api/v1/ingest` and `/healthz` skip the password so Notehub can post readings (ingest is still protected by
the ingest token). Everything else asks for a login.

Server: Ubuntu 24.04, x86_64. Its address is `Domain` in your `deploy/deploy.config.psd1`.

First time on a PC, create that file from the template and fill it in:

```powershell
Copy-Item deploy\deploy.config.example.psd1 deploy\deploy.config.psd1
```

## TL;DR: deploy an update

From PowerShell in the repo root:

```powershell
.\deploy\deploy.ps1
```

That one command:

1. runs `cargo test` and builds a static Linux binary in WSL ([build-linux.sh](../deploy/build-linux.sh))
2. uploads the binary, `install.sh`, `waterwatch.service` and `Caddyfile` to `~/waterwatch-deploy/` on the server
3. runs [install.sh](../deploy/install.sh) on the server. It stops the app, backs up the database, installs the new
   binary and service, starts the app and health-checks it (**rolls back to the previous binary automatically
   if it doesn't come up**), then re-renders the Caddy config and reloads Caddy if anything changed
4. checks that the server's binary SHA-256 matches the one just built and that `https://<domain>/healthz` answers

It stops at the first failure with a non-zero exit code.

| Option | Use |
|---|---|
| `-SkipTests` | faster build, skips `cargo test` |
| `-SkipBuild` | re-deploy the existing `deploy\out\waterwatch` |
| `-Rollback` | put the previous binary back and restart |
| `-Setup` | first install on a new server, or change the domain / web password (prompts for the password) |
| `-Server`, `-Domain`, `-KeyPath`, … | override `deploy.config.psd1` for one run |

Settings (server, SSH user, key path, domain, web login, WSL distro) live in
`deploy/deploy.config.psd1` (git-ignored; template:
[deploy.config.example.psd1](../deploy/deploy.config.example.psd1)).

### What's in `deploy/`

| File | Role |
|---|---|
| `deploy.ps1` | the orchestrator you run on your PC |
| `deploy.config.example.psd1` | template for `deploy.config.psd1` |
| `deploy.config.psd1` | your server and key settings (git-ignored) |
| `build-linux.sh` | runs in WSL: installs Rust/musl on first use, tests, builds `deploy/out/waterwatch` (x86_64, static) |
| `install.sh` | runs on the server with `update` (the default), `setup <domain> <login>` or `rollback` |
| `waterwatch.service` | systemd unit (localhost:8080, hardened, restarts on failure) |
| `Caddyfile` | Caddy template. Edits take effect on the next deploy |

## Prerequisites on your PC (one time)

- **WSL with Ubuntu** (`wsl --install -d Ubuntu`). The first build installs Rust and `musl-tools` and asks for
  your WSL password once. Build output goes to `~/waterwatch-target` inside WSL, keeping gigabytes out of OneDrive.
- **The Lightsail SSH key**: Lightsail console → Account → SSH keys → download the default key, and save it as
  `~\.ssh\your-lightsail-key.pem` (or change `KeyPath` in the config). Windows' `ssh` refuses keys that
  other users can read, so lock it down once:
  ```powershell
  $key = "$HOME\.ssh\your-lightsail-key.pem"
  icacls $key /inheritance:r /grant:r "$($env:USERNAME):R"
  ```
- If PowerShell refuses to run the script, run `Set-ExecutionPolicy -Scope CurrentUser RemoteSigned` once.

## Setting up a new server (one time)

1. **Create the instance**: Lightsail → Create instance → Linux/Unix → OS only → **Ubuntu 24.04**, x86_64.
   The smallest plan is enough.
2. **Networking → Create static IP** and attach it. Without one, the IP changes when the instance stops.
3. **Networking → IPv4 firewall**: allow **HTTPS (443)** and keep HTTP (80, needed for the certificate check)
   and SSH (22). Do **not** open 8080.
4. **DNS**: create an **A record** for your hostname pointing at the static IP. With no domain, use
   `<ip-with-dashes>.sslip.io` (e.g. `3-15-22-41.sslip.io`), which needs no setup.
5. Put the hostname into `Server` and `Domain` in `deploy.config.psd1`, then run:
   ```powershell
   .\deploy\deploy.ps1 -Setup
   ```
   It creates the `waterwatch` system user, **generates the ingest token and prints it** (copy it for Notehub;
   it's stored in `/etc/waterwatch/waterwatch.env`), installs the service and Caddy, and asks for the web
   password. The login name is `WebLogin` in `deploy\deploy.config.psd1`. There is no default password, and the
   site is public, so choose a strong one. The first HTTPS load may take ~30 s while Caddy obtains the certificate.
6. **Snapshots**: Lightsail → instance → Snapshots → **Enable automatic snapshots** for daily whole-disk backups.
7. **Point Notehub at it**: route URL `https://<domain>/api/v1/ingest`, header `X-Ingest-Token: <token>`.
   See [notehub-route.md](notehub-route.md).

## Server layout

| Path | Contents |
|---|---|
| `/opt/waterwatch/waterwatch` | the running binary (`waterwatch.prev` = previous one, used by rollback) |
| `/var/lib/waterwatch/waterwatch.db` | the database (plus `-wal`/`-shm`) |
| `/var/backups/waterwatch/<UTC timestamp>/` | database copy taken before each deploy (newest 10 kept) |
| `/etc/waterwatch/waterwatch.env` | `WATERWATCH_INGEST_TOKEN` (root/waterwatch only) |
| `/etc/waterwatch/caddy.vars` | domain, web login and password hash used to render the Caddyfile (root only) |
| `/etc/caddy/Caddyfile` | rendered Caddy config (don't edit by hand; edit `deploy/Caddyfile` and deploy) |
| `~ubuntu/waterwatch-deploy/` | upload staging folder (overwritten each deploy) |

## Day-to-day

SSH in with `ssh -i $HOME\.ssh\your-lightsail-key.pem ubuntu@waterwatch.example.com`.

| Task | Command |
|---|---|
| Deploy | `.\deploy\deploy.ps1` (PC) |
| Undo last deploy | `.\deploy\deploy.ps1 -Rollback` (PC) |
| Change web password | `.\deploy\deploy.ps1 -Setup` (PC) |
| Health | `curl.exe https://waterwatch.example.com/healthz` (PC) |
| App logs | `journalctl -u waterwatch -f` |
| Caddy logs | `journalctl -u caddy -f` |
| Restart | `sudo systemctl restart waterwatch` |
| Show ingest token | `sudo cat /etc/waterwatch/waterwatch.env` |
| List DB backups | `sudo ls /var/backups/waterwatch` |

### Restoring a database backup

```bash
sudo systemctl stop waterwatch
sudo rm -f /var/lib/waterwatch/waterwatch.db-wal /var/lib/waterwatch/waterwatch.db-shm
sudo cp -a /var/backups/waterwatch/<timestamp>/waterwatch.db* /var/lib/waterwatch/
sudo systemctl start waterwatch
```

### Rotating the ingest token

Edit `/etc/waterwatch/waterwatch.env` (e.g. `WATERWATCH_INGEST_TOKEN=$(openssl rand -hex 24)`),
`sudo systemctl restart waterwatch`, then update the header in the Notehub route.

## Troubleshooting

- **Build fails in WSL with `\r` errors**: the scripts must have LF line endings. `.gitattributes` enforces this on
  checkout. If a file was edited on Windows, convert it with `dos2unix deploy/*.sh`.
- **`Permission denied (publickey)`**: wrong key or unrestricted key permissions (see the `icacls` step above).
- **"failed its health check" during deploy**: the previous binary was restored automatically. Look at the
  printed journal lines or run `journalctl -u waterwatch -n 50` on the server.
- **Public health check fails but the deploy succeeded**: check the Lightsail firewall (443/80), DNS, and
  `journalctl -u caddy`.
