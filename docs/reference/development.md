# Development and tests

```bash
git clone https://github.com/jwklijnsma/test-app.git && cd test-app
cp .env.example .env                      # set TP_GATE_TOKEN
cargo run -- key:generate
cargo run -- migrate
TP_ADMIN_PASSWORD='a long password' cargo run -- tarpit:user you@example.net

# in one terminal, with the same token as in .env
TP_GATE_TOKEN=... TP_DATA=./storage/gate cargo run -p tarpit-gate
# in another one
cargo run                                 # http://localhost:8000
```

You need Rust 1.99 or newer.

| Where | What |
|---|---|
| `gate/src/` | The gate: `traps.rs` and `decoys.rs`, `detect.rs` (points), `visitors.rs`, `admin.rs` (check, API) |
| `src/` | The GUI: `routes/web.rs`, `http/handlers/`, `models/`, `services/`, `console/` |
| `resources/views/`, `public/` | Templates, CSS and JavaScript. There is no build step. |
| `charts/`, `deploy/` | Helm chart and Compose file |

## Tests

```bash
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# single sign-on, with a small OpenID Connect provider
cargo build && python3 tests/test_sso.py

# everything in containers, behind Traefik
TP_E2E_BUILD=1 tests/e2e/run.sh
tests/e2e/run.sh down
```

## Releases

Every change is a pull request. Merging one makes a release: the label `release:minor` or `release:major` raises
that part of the version, otherwise the patch number goes up.
