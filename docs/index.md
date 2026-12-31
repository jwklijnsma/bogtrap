# Bogtrap

Decoys for your website that catch AI attack agents such as ARTEX, keep them busy, and block them.

An AI attack agent reads everything and tries what it finds. Bogtrap gives it something to find:
pages people never see and search engines are told to skip. Whoever goes in deep enough is caught,
and your proxy refuses that address on the whole site.

![Overview](assets/overview.png)

## How the parts fit

```mermaid
flowchart LR
  v([Visitor]) --> proxy[Your proxy]
  a([Attack agent]) --> proxy
  proxy -- "may this one in?<br>:7001" --> gate[Gate]
  proxy -- "decoy paths<br>:7000" --> gate
  proxy --> site[Your site]
  you([You]) --> panel[Web GUI<br>:8080]
  panel -- "settings, catches<br>:7001" --> gate
```

The gate is a small program of its own. When the GUI is down, it goes on with the last settings.

## Where to start

| You want to | Read |
|---|---|
| See it work | [Quick start](getting-started/quickstart.md) |
| Install it to stay | [Docker Compose](install/compose.md) or [Kubernetes](install/kubernetes.md) |
| Put it in front of a site | [Connect your site](guide/connect.md) |
| Protect a hosting server | [DirectAdmin](modules/directadmin.md) or [Plesk](modules/plesk.md) |
| Use it with nginx, Apache or Traefik | [Modules](modules/index.md) |
| Know what catches an agent | [Traps and points](guide/traps.md) |
| Test it with your own ARTEX | [Test it](guide/test.md) |
| Know what it does not do | [Limits](reference/limits.md) |
