# Connect your site

**Connect your site** in the GUI has the lines for Traefik, nginx and Caddy, with your own path
filled in. There are three steps:

1. **Your proxy asks the gate** about every request (`/check`): 200 means go on, 403 means refuse.
   Paths of decoys go to the gate itself.
2. **robots.txt** tells search engines to stay out of the decoys.
3. **A hidden link** on your site leads to the first decoy.

!!! tip "Start by watching"
    Turn off **Block caught visitors** under **Settings** for the first days, and see who is
    caught. Put your office, monitoring and own security scanner under **Never block**.

## Choose your own path

The default, `ops-archive`, is in this public documentation. Pick another one under **Settings** that
fits your site, and change it in the proxy, robots.txt and the link as well.

## The visitor's address

Everything depends on it. The gate reads the last address in `X-Forwarded-For`, which is the one
your proxy adds; what a visitor puts in front is ignored. It only does so for a request from a private address
(`BT_TRUSTED_PROXIES`).

With a CDN in front of your proxy, set `BT_PROXY_HOPS=2`. When a check comes without an address,
nobody is blocked and the GUI warns you.

## With a module, or without

The lines in the GUI use what the proxies have themselves. There are also [modules](../modules/index.md)
for nginx, Apache and Traefik, and plugins for DirectAdmin and Plesk.

| | Built in | Module |
|---|---|---|
| Something to install | no | yes |
| Gate is down | your site is down too | your site stays up, nobody is checked |
| Link to the decoys | you put it in your HTML | in a header, on every page |

Without a module, run the gate next to the proxy and watch `/healthz` on port 7001.

## A firewall

`http://<gate>:7001/blocklist.txt` has one blocked address or network per line. Use any user name,
and `BT_GATE_TOKEN` as password.

```bash
curl -fsS -u "firewall:$BT_GATE_TOKEN" http://192.168.1.10:7001/blocklist.txt
```
