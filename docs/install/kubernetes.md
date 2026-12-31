# Kubernetes

```bash
helm upgrade --install bogtrap oci://ghcr.io/jwklijnsma/charts/bogtrap \
  --namespace bogtrap --create-namespace \
  --set panelUrl=https://bogtrap.example.net --set admin.email=you@example.net \
  --set panel.ingress.enabled=true --set panel.ingress.host=bogtrap.example.net
```

The notes after the installation say how to read the generated password. While the images are
private, make a pull secret and set `imagePullSecrets`.

## The decoys

The chart can make an Ingress for one site, next to the one your site has:

```yaml
gate:
  ingress:
    enabled: true
    host: shop.example.net
    paths: [/ops-archive, /.env]
```

## The check

The network policy lets in the namespaces `ingress-nginx` and `traefik`. Is your controller
somewhere else? Set `networkPolicy.proxyNamespaces`.

=== "ingress-nginx"

    On the Ingress of your site:

    ```yaml
    nginx.ingress.kubernetes.io/auth-url: http://bogtrap-gate-admin.bogtrap.svc.cluster.local:7001/check
    nginx.ingress.kubernetes.io/auth-snippet: |
      proxy_set_header X-Forwarded-For $remote_addr;
    ```

    Snippets are off by default in ingress-nginx (`allow-snippet-annotations`).

=== "Traefik"

    ```yaml
    apiVersion: traefik.io/v1alpha1
    kind: Middleware
    metadata: { name: bogtrap }
    spec:
      forwardAuth:
        address: http://bogtrap-gate-admin.bogtrap.svc.cluster.local:7001/check
    ```

Traffic must arrive with the visitor's own address: `externalTrafficPolicy: Local` on the
service of the controller. Otherwise every visitor looks like a node of the cluster, and one
catch blocks many.
