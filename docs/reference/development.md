# Development and tests

```bash
git clone https://github.com/jwklijnsma/bogtrap.git && cd bogtrap
cp .env.example .env                      # set BT_GATE_TOKEN
cargo run -- key:generate
cargo run -- migrate
BT_ADMIN_PASSWORD='a long password' cargo run -- bogtrap:user you@example.net

# in one terminal, with the same token as in .env
BT_GATE_TOKEN=... BT_DATA=./storage/gate cargo run -p bogtrap-gate
# in another one
cargo run                                 # http://localhost:8000
```

You need Rust 1.99 or newer.

| Where | What |
|---|---|
| `gate/src/` | The gate: `traps.rs` and `decoys.rs`, `detect.rs` (points), `visitors.rs`, `admin.rs` (check, API) |
| `src/` | The GUI: `routes/web.rs`, `http/handlers/`, `models/`, `services/`, `console/` |
| `resources/views/`, `public/` | Templates, CSS and JavaScript. There is no build step. |
| `modules/` | nginx, Apache, Traefik, DirectAdmin and Plesk; `host/` installs the gate on a server |
| `charts/`, `deploy/` | Helm chart and Compose file |

## Tests

```bash
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# single sign-on, with a small OpenID Connect provider
cargo build && python3 tests/test_sso.py

# the modules in real web servers, and the pages of the panels
sudo apt install apache2-dev libpcre2-dev zlib1g-dev php-cli
tests/modules/run.sh && tests/modules/panels.sh

# everything in containers, behind Traefik
BT_E2E_BUILD=1 tests/e2e/run.sh
tests/e2e/run.sh down
```

## Releases

Every change is a pull request. Merging one makes a release: the label `release:minor` or `release:major` raises
that part of the version, otherwise the patch number goes up.
