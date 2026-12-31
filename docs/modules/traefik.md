# Traefik

One middleware for the check and the decoys, instead of `forwardAuth` and a second router.

## Install

Unpack `bogtrap-traefik-*.tar.gz` from the release so that Traefik finds it as a local plugin:

```bash
mkdir -p plugins-local/src/github.com/jwklijnsma/bogtrap
tar xzf bogtrap-traefik-*.tar.gz -C plugins-local/src/github.com/jwklijnsma/bogtrap
```

`plugins-local` belongs in the working directory of Traefik, which is `/` in the container. In the
static configuration:

```yaml
experimental:
  localPlugins:
    bogtrap:
      moduleName: github.com/jwklijnsma/bogtrap/modules/traefik
```

## Use

```yaml
http:
  middlewares:
    bogtrap:
      plugin:
        bogtrap:
          check: http://gate:7001
          decoys: http://gate:7000
          path: ops-archive
  routers:
    shop:
      rule: Host(`shop.example.net`)
      middlewares: [bogtrap]
      service: shop
```

| Setting | Default | |
|---|---|---|
| `check` | `http://127.0.0.1:7001` | Private port of the gate |
| `decoys` | | Port with the decoys. Empty: only block |
| `path` | `ops-archive` | The path under **Settings** in Bogtrap |
| `link` | `true` | The `Link` header |
| `key` | | `BT_PROXY_KEY` of the gate |
| `timeout` | `250ms` | |
| `depth` | `0` | Proxies in front of Traefik, such as `1` for a CDN |

It is not in the plugin catalog of Traefik. That needs a public repository of its own.
