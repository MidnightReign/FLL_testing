#!/usr/bin/env bash
# Install or update WaterWatch + Caddy on an Ubuntu server. Normally run by deploy/deploy.ps1.
#
#   sudo bash install.sh                          update: back up DB, install binary + service,
#                                                 refresh Caddy config, health-check (auto-rollback on failure)
#   sudo bash install.sh setup <domain> <login>   first install, or change domain / web password
#                                                 (installs Caddy, prompts for the web password)
#   sudo bash install.sh rollback                 restore the previous binary and restart
#
# Expects these files next to this script: waterwatch, waterwatch.service, Caddyfile.
set -euo pipefail
cd "$(dirname "$0")"

APP_DIR=/opt/waterwatch
BIN=$APP_DIR/waterwatch
DATA_DIR=/var/lib/waterwatch
CONF_DIR=/etc/waterwatch
CADDY_VARS=$CONF_DIR/caddy.vars          # domain, login and password hash, so updates can re-render the Caddyfile
BACKUP_DIR=/var/backups/waterwatch
KEEP_BACKUPS=10
HEALTH_URL=http://127.0.0.1:8080/healthz

log()  { echo ">>> $*"; }
die()  { echo "ERROR: $*" >&2; exit 1; }

[ "$(id -u)" = 0 ] || die "Run with sudo."

wait_healthy() {
  for _ in $(seq 1 20); do
    curl -fsS --max-time 2 "$HEALTH_URL" >/dev/null 2>&1 && return 0
    sleep 0.5
  done
  return 1
}

rollback() {
  [ -f "$BIN.prev" ] || die "No previous binary ($BIN.prev) to roll back to."
  log "Rolling back to previous binary"
  install -m 755 "$BIN.prev" "$BIN"
  systemctl restart waterwatch
  wait_healthy && log "Rollback healthy: $(curl -s "$HEALTH_URL")" || die "Still unhealthy after rollback; see: journalctl -u waterwatch -n 50"
}

backup_db() {
  compgen -G "$DATA_DIR/waterwatch.db*" >/dev/null || return 0
  local dest
  dest="$BACKUP_DIR/$(date -u +%Y%m%d-%H%M%S)"
  install -d -m 700 "$dest"
  cp -a "$DATA_DIR"/waterwatch.db* "$dest/"
  log "Database backed up to $dest"
  # keep only the newest $KEEP_BACKUPS
  ls -1dt "$BACKUP_DIR"/*/ 2>/dev/null | tail -n +$((KEEP_BACKUPS + 1)) | xargs -r rm -rf
}

install_app() {
  [ "$(uname -m)" = x86_64 ] || die "This binary is x86_64 but the server is $(uname -m)."
  [ -f waterwatch ] || die "Missing ./waterwatch binary next to this script."

  id waterwatch >/dev/null 2>&1 || useradd --system --home "$DATA_DIR" --shell /usr/sbin/nologin waterwatch
  install -d -m 755 "$APP_DIR"
  install -d -m 750 -o root -g waterwatch "$CONF_DIR"
  if [ ! -f "$CONF_DIR/waterwatch.env" ]; then
    local token
    token=$(openssl rand -hex 24)
    echo "WATERWATCH_INGEST_TOKEN=$token" > "$CONF_DIR/waterwatch.env"
    chmod 640 "$CONF_DIR/waterwatch.env"
    chgrp waterwatch "$CONF_DIR/waterwatch.env"
    log "Generated ingest token (put this in the Notehub route's X-Ingest-Token header):"
    log "  $token"
    log "It is stored in $CONF_DIR/waterwatch.env"
  fi

  # Stop first so the database backup is consistent.
  systemctl stop waterwatch 2>/dev/null || true
  backup_db
  [ -f "$BIN" ] && cp -a "$BIN" "$BIN.prev"
  install -m 755 waterwatch "$BIN"
  install -m 644 waterwatch.service /etc/systemd/system/waterwatch.service
  systemctl daemon-reload
  systemctl enable waterwatch >/dev/null
  systemctl start waterwatch

  if wait_healthy; then
    log "App healthy: $(curl -s "$HEALTH_URL")"
  else
    echo "New binary failed its health check:" >&2
    journalctl -u waterwatch -n 20 --no-pager >&2 || true
    [ -f "$BIN.prev" ] && rollback
    die "Deploy failed (previous version restored if there was one)."
  fi
}

install_caddy_pkg() {
  command -v caddy >/dev/null && return 0
  log "Installing Caddy"
  apt-get update
  apt-get install -y debian-keyring debian-archive-keyring apt-transport-https curl gpg
  curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/gpg.key' | gpg --dearmor --yes -o /usr/share/keyrings/caddy-stable-archive-keyring.gpg
  curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/debian.deb.txt' > /etc/apt/sources.list.d/caddy-stable.list
  chmod o+r /usr/share/keyrings/caddy-stable-archive-keyring.gpg /etc/apt/sources.list.d/caddy-stable.list
  apt-get update
  apt-get install -y caddy
}

# Render deploy/Caddyfile with the saved domain/login/hash; reload Caddy only if it changed.
render_caddy() {
  # shellcheck disable=SC1090
  . "$CADDY_VARS"
  local tmp
  tmp=$(mktemp)
  sed -e "s|__DOMAIN__|$DOMAIN|g" -e "s|__USER__|$LOGIN|g" -e "s|__HASH__|$HASH|g" Caddyfile > "$tmp"
  if cmp -s "$tmp" /etc/caddy/Caddyfile; then
    rm -f "$tmp"; log "Caddy config unchanged"; return 0
  fi
  caddy validate --config "$tmp" --adapter caddyfile >/dev/null 2>&1 || { caddy validate --config "$tmp" --adapter caddyfile; rm -f "$tmp"; die "New Caddyfile is invalid; Caddy left as it was."; }
  install -m 644 "$tmp" /etc/caddy/Caddyfile
  rm -f "$tmp"
  systemctl reload caddy || systemctl restart caddy
  log "Caddy config updated and reloaded"
}

save_caddy_vars() {  # DOMAIN LOGIN HASH
  umask 077
  printf "DOMAIN='%s'\nLOGIN='%s'\nHASH='%s'\n" "$1" "$2" "$3" > "$CADDY_VARS"
  chmod 600 "$CADDY_VARS"
}

# Servers set up before caddy.vars existed: recover the values from the live Caddyfile once.
migrate_caddy_vars() {
  [ -f "$CADDY_VARS" ] && return 0
  [ -f /etc/caddy/Caddyfile ] || return 0
  local domain login hash
  domain=$(awk '/^[^#[:space:]].*\{$/ {print $1; exit}' /etc/caddy/Caddyfile)
  read -r login hash < <(awk '/basic_auth/ {getline; print $1, $2; exit}' /etc/caddy/Caddyfile)
  if [ -n "$domain" ] && [ -n "$login" ] && [ -n "$hash" ]; then
    save_caddy_vars "$domain" "$login" "$hash"
    log "Saved existing Caddy settings to $CADDY_VARS"
  fi
}

case "${1:-update}" in
  update)
    install_app
    migrate_caddy_vars
    if [ -f "$CADDY_VARS" ] && command -v caddy >/dev/null; then
      render_caddy
    else
      log "Caddy not set up yet; run: sudo bash install.sh setup <domain> <login>"
    fi
    ;;
  setup)
    DOMAIN=${2:?usage: install.sh setup <domain> <login>}
    LOGIN=${3:?usage: install.sh setup <domain> <login>}
    install_app
    install_caddy_pkg
    # There is deliberately no default password.
    read -r -s -p "Password for web login '$LOGIN': " PASSWORD </dev/tty || PASSWORD=
    echo
    [ -n "$PASSWORD" ] || die "A web password is required."
    HASH=$(caddy hash-password --plaintext "$PASSWORD")
    unset PASSWORD
    save_caddy_vars "$DOMAIN" "$LOGIN" "$HASH"
    render_caddy
    echo
    log "Done. Open https://$DOMAIN/ (first load may take ~30s while the certificate is issued)."
    ;;
  rollback)
    rollback
    ;;
  *)
    die "Unknown command '$1'. Use: update | setup <domain> <login> | rollback"
    ;;
esac
