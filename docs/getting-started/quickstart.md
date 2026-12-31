# Quick start

You need Docker with Compose. The examples use `192.168.1.10` for the machine that runs Tarpit.

## 1. Start it

```bash
git clone https://github.com/jwklijnsma/test-app.git && cd test-app
cp deploy/.env.example deploy/.env
```

Fill in `deploy/.env`:

- `TP_PANEL_URL`: the address of this machine, with port 8080.
- `TP_ADMIN_PASSWORD`: at least 12 characters.
- `TP_GATE_TOKEN`: the output of `openssl rand -hex 32`.

```bash
docker compose -f deploy/docker-compose.yml up -d
```

Open `http://192.168.1.10:8080` and sign in.

!!! note "Error 400?"
    The GUI only answers to the host name in `TP_PANEL_URL`. Open exactly that address.

## 2. Walk into a trap

On the same machine, without a proxy, play the attacker with a made-up address:

```bash
python3 tests/e2e/agent.py http://127.0.0.1:7000 folders 203.0.113.7
```

This takes about two minutes: the answers are slow. Then **Visitors** in the GUI shows
`203.0.113.7` as blocked, with every step it took.

## 3. Your own site

Open **Connect your site** in the GUI, or read [the explanation](../guide/connect.md).
