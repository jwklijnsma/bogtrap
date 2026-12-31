# Configuration

What the traps do is set in the GUI. The rest comes from the environment.

## Gate

| Variable | Default | What |
|---|---|---|
| `BT_GATE_TOKEN` | | Shared with the GUI, at least 24 characters. Or `BT_GATE_TOKEN_FILE` |
| `BT_TRUSTED_PROXIES` | private addresses | Whose `X-Forwarded-For` counts |
| `BT_PROXY_HOPS` | `1` | Proxies that add to `X-Forwarded-For` |
| `BT_PROXY_KEY` | | Only believe a proxy that sends this in `X-Bogtrap-Key` |
| `BT_MAX_HELD` | `256` | Slow answers at the same time; above it, answers are fast |
| `BT_LISTEN` | `0.0.0.0:7000` | The decoys |
| `BT_ADMIN_LISTEN` | `0.0.0.0:7001` | Check, blocklist, metrics, admin API |
| `BT_DATA` | `/data` | Where it keeps who is caught |
| `BT_LOG` | `info` | Log level |

## GUI

| Variable | Default | What |
|---|---|---|
| `APP_URL` | | Its own address; it answers to no other name |
| `BT_GATE_URL` | `http://127.0.0.1:7001` | The gate |
| `BT_GATE_TOKEN` | | The same as on the gate |
| `BT_PUBLIC_PAGE` | `true` | Explain Bogtrap to people who are not signed in |
| `BT_REQUIRE_2FA` | `false` | Everybody must set up two-factor authentication |
| `BT_ADMIN_EMAIL`, `BT_ADMIN_PASSWORD` | | First administrator, on the first start only |
| `DB_CONNECTION`, `DATABASE_URL` | SQLite in `/data` | `postgres` works too |
| `BT_OIDC_...` | | [Single sign-on](../guide/sso.md) |

## Alerts

The webhook gets a `POST` for every catch:

```json
{
  "event": "caught",
  "text": "Bogtrap caught 203.0.113.7 on shop.example.net (blocked): Forged a token.",
  "content": "the same text, for Discord",
  "address": "203.0.113.7",
  "host": "shop.example.net",
  "score": 100,
  "signals": ["forged_token"],
  "blocked_until": 1798837200
}
```

## Metrics

On port 7001 at `/metrics`: `bogtrap_caught_total`, `bogtrap_blocked`, `bogtrap_refused_total`,
`bogtrap_checks_total`, `bogtrap_checks_unknown_total`, `bogtrap_decoy_requests_total`,
`bogtrap_held` and `bogtrap_held_seconds_total`.
