# Configuration

What the traps do is set in the GUI. The rest comes from the environment.

## Gate

| Variable | Default | What |
|---|---|---|
| `TP_GATE_TOKEN` | | Shared with the GUI, at least 24 characters. Or `TP_GATE_TOKEN_FILE` |
| `TP_TRUSTED_PROXIES` | private addresses | Whose `X-Forwarded-For` counts |
| `TP_PROXY_HOPS` | `1` | Proxies that add to `X-Forwarded-For` |
| `TP_MAX_HELD` | `256` | Slow answers at the same time; above it, answers are fast |
| `TP_LISTEN` | `0.0.0.0:7000` | The decoys |
| `TP_ADMIN_LISTEN` | `0.0.0.0:7001` | Check, blocklist, metrics, admin API |
| `TP_DATA` | `/data` | Where it keeps who is caught |
| `TP_LOG` | `info` | Log level |

## GUI

| Variable | Default | What |
|---|---|---|
| `APP_URL` | | Its own address; it answers to no other name |
| `TP_GATE_URL` | `http://127.0.0.1:7001` | The gate |
| `TP_GATE_TOKEN` | | The same as on the gate |
| `TP_PUBLIC_PAGE` | `true` | Explain Tarpit to people who are not signed in |
| `TP_REQUIRE_2FA` | `false` | Everybody must set up two-factor authentication |
| `TP_ADMIN_EMAIL`, `TP_ADMIN_PASSWORD` | | First administrator, on the first start only |
| `DB_CONNECTION`, `DATABASE_URL` | SQLite in `/data` | `postgres` works too |
| `TP_OIDC_...` | | [Single sign-on](../guide/sso.md) |

## Alerts

The webhook gets a `POST` for every catch:

```json
{
  "event": "caught",
  "text": "Tarpit caught 203.0.113.7 on shop.example.net (blocked): Forged a token.",
  "content": "the same text, for Discord",
  "address": "203.0.113.7",
  "host": "shop.example.net",
  "score": 100,
  "signals": ["forged_token"],
  "blocked_until": 1798837200
}
```

## Metrics

On port 7001 at `/metrics`: `tarpit_caught_total`, `tarpit_blocked`, `tarpit_refused_total`,
`tarpit_checks_total`, `tarpit_checks_unknown_total`, `tarpit_decoy_requests_total`,
`tarpit_held` and `tarpit_held_seconds_total`.
