# Apache

```bash
sudo ./setup.sh --web apache
```

from the [host package](index.md#on-a-server-without-a-panel) builds `mod_bogtrap` with `apxs`, for every
virtual host of the server.

## By hand

```bash
apxs -i -c modules/apache/mod_bogtrap.c
```

```apache
LoadModule bogtrap_module modules/mod_bogtrap.so
Bogtrap On
BogtrapGate 127.0.0.1:7001
BogtrapLink /ops-archive/
ProxyPass "/ops-archive" "http://127.0.0.1:7000/ops-archive" flushpackets=on
<Location "/ops-archive">
    Bogtrap Off
    ProxyPreserveHost On
</Location>
```

| Directive | Default | Where |
|---|---|---|
| `Bogtrap` | `Off` | Server, virtual host, directory, location |
| `BogtrapLink` | | The same. Path of the first decoy, for the `Link` header |
| `BogtrapGate` | `127.0.0.1:7001` | Server, virtual host |
| `BogtrapTimeout` | `250` | Server, virtual host, in milliseconds |
| `BogtrapKey` | | Server, virtual host. `BT_PROXY_KEY` of the gate |

Not in `.htaccess`: a website that was broken into must not be able to turn it off.

The module uses the address Apache has for the visitor: behind a proxy, set up `mod_remoteip` first.
