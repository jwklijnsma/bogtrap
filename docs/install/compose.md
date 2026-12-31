# Docker Compose

Follow the [quick start](../getting-started/quickstart.md); this page has what matters when it stays.

## Ports

| Port | What | Who needs it |
|---|---|---|
| 7000 | The decoys | Your proxy |
| 7001 | The check, blocklist, metrics, admin API | Your proxy, monitoring, firewall |
| 8080 | The GUI | You |

7000 and 7001 are only open on the machine itself. With the proxy on another machine, set
`BT_DECOY_BIND` and `BT_CHECK_BIND` to the private address of this one.

!!! warning "Keep port 7001 off the internet"
    The check and the metrics ask for no password, because a proxy cannot give one.

## Updating

```bash
docker compose -f deploy/docker-compose.yml pull
docker compose -f deploy/docker-compose.yml up -d
```

## Backup

Two volumes: `gate` (who is caught, and the secret behind the decoys) and `panel` (users and
settings). Without the `gate` volume, decoy keys that were handed out are no longer recognised.
