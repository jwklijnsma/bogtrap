# Modules

| | For | What you get |
|---|---|---|
| [nginx](nginx.md) | A server with nginx | The gate, the module and its configuration |
| [Apache](apache.md) | A server with Apache 2.4 | The same |
| [OpenLiteSpeed](openlitespeed.md) | OpenLiteSpeed 1.8 and 1.9 | The module; its configuration by hand |
| [Traefik](traefik.md) | Traefik 3 | A middleware that does the check and the decoys |
| [DirectAdmin](directadmin.md) | Apache, nginx, nginx_apache or OpenLiteSpeed | All websites of the server, with a page for the admin |
| [Plesk](plesk.md) | Plesk Obsidian on Linux | The same |

They all do this (nginx alone on DirectAdmin [does less](directadmin.md)):

- **Ask the gate** about every request, and refuse who is caught.
- **Let everybody in when the gate is away** or takes longer than 250 ms (OpenLiteSpeed: 50 ms). The log says so.
- **Send the decoy paths** to the gate.
- **Leave a hint for agents**: a `Link` header on HTML pages. Browsers do nothing with it.

The packages are with each [release](https://github.com/jwklijnsma/bogtrap/releases).

## On a server without a panel

```bash
tar xzf bogtrap-host-*.tar.gz && cd bogtrap-host-*/
sudo ./setup.sh --web apache      # or nginx, or none for only the gate
```

This makes a service `bogtrap-gate` that only listens on the machine itself. There is no GUI on
the server; the token for the [API](../reference/configuration.md) is in `/etc/bogtrap/panel.token`.
To use the GUI of Bogtrap with this gate, point `BT_GATE_URL` and `BT_GATE_TOKEN` at it.

A changed path of the decoys reaches the web server by itself: `bogtrap-apply` writes the
configuration, tests it, and puts the old one back when the web server does not accept it.

Remove it with `sudo /usr/local/lib/bogtrap/remove.sh`, and add `--purge` to remove the list of
who was caught too.

## Why there is a proxy key

On a server with customers, everybody who can run PHP can reach the gate. Without the key they
could say "203.0.113.7 is ARTEX" and have anybody blocked. The gate only believes who sends
`BT_PROXY_KEY`, and only the web server can read it.
