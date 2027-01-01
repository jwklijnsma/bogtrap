# Bogtrap

Decoys for your website that catch AI attack agents such as ARTEX, keep them busy, and block them.
Inspired by [tarpits.ai](https://tarpits.ai/), but self-hosted, and it does the blocking too.

- **Five traps**: endless folders, a decoy `.env` with a key made for each visitor, a guest token
  that begs to be forged, a note only AI agents act on, and a decoy sign-in.
- **Blocks the rest of your site**: Traefik, nginx or Caddy asks Bogtrap about every request. There
  is a blocklist for firewalls as well.
- **Modules** for nginx, Apache, OpenLiteSpeed and Traefik, and plugins for DirectAdmin and Plesk.
- **Slow answers** that cost the attacker minutes and you a few kilobytes.
- **A web GUI** with who was caught, why, and every step they took. Alerts by webhook, Prometheus
  metrics, an audit log, two-factor and single sign-on.
- **No striking back**: nothing runs on the other side or damages it.

Written in Rust. The GUI uses [Laravel for Rust](https://laravel.com/rust) (beta); the gate, with
the decoys and the check, is a separate program that keeps working when the GUI is down.

![An agent that was caught](docs/assets/visitor.png)

**Documentation: <https://jwklijnsma.github.io/bogtrap/>** (or [docs/](docs/index.md) here)

## Try it

```bash
git clone https://github.com/jwklijnsma/bogtrap.git && cd bogtrap
cp deploy/.env.example deploy/.env    # set the address, a password and a token
docker compose -f deploy/docker-compose.yml up -d
```

Sign in at the address you set, open **Connect your site** and copy the lines for your proxy.

## Kubernetes

```bash
helm upgrade --install bogtrap oci://ghcr.io/jwklijnsma/charts/bogtrap \
  --namespace bogtrap --create-namespace \
  --set panelUrl=https://bogtrap.example.net --set admin.email=you@example.net
```

## Status

Early. Read [Limits](docs/reference/limits.md) first. Use it only on sites you own.

## Development

```bash
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
BT_E2E_BUILD=1 tests/e2e/run.sh      # a site behind Traefik and a stand-in for an attack agent
```

MIT licensed.
