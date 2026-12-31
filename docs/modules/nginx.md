# nginx

A dynamic module. It does not hold up nginx while it waits for the gate.

```bash
sudo ./setup.sh --web nginx
```

from the [host package](index.md#on-a-server-without-a-panel) builds the module for the nginx you have,
which must be built with `--with-compat`; the packages of nginx.org, Debian, Ubuntu and RHEL are. Then
add one line to every `server` block:

```nginx
include /etc/bogtrap/nginx-locations.conf;
```

!!! warning "After an update of nginx"
    A module only loads in the version it was built for. Run `setup.sh` again **before** nginx
    restarts, or nginx does not start.

## By hand

```bash
modules/nginx/build.sh /tmp           # or build.sh /tmp 1.28.0
```

```nginx
load_module /tmp/ngx_http_bogtrap_module.so;

http {
    bogtrap on;
    bogtrap_gate 127.0.0.1:7001;
    bogtrap_link /ops-archive/;
}
```

| Directive | Default | |
|---|---|---|
| `bogtrap` | `off` | |
| `bogtrap_gate` | `127.0.0.1:7001` | An address, or a name that is looked up once at the start |
| `bogtrap_timeout` | `250ms` | |
| `bogtrap_key` | | `BT_PROXY_KEY` of the gate |
| `bogtrap_link` | | Path of the first decoy, for the `Link` header |

All of them work in `http`, `server` and `location`. The module uses the address nginx has for the
visitor: behind a CDN, set up `real_ip_header` first.
