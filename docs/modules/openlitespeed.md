# OpenLiteSpeed

One module for the whole server, tested with OpenLiteSpeed 1.8.5 and 1.9.1. On DirectAdmin, use the
[plugin](directadmin.md): it does all of this. On another server:

1. Install the gate from the host package: `sudo ./setup.sh --web none`.
2. Copy the module:
   `sudo install -m 755 openlitespeed/bogtrap-$(uname -m).so /usr/local/lsws/modules/bogtrap.so`
3. Put the `BT_PROXY_KEY` of `/etc/bogtrap/gate.env` in `/etc/bogtrap/proxy.key`, with mode 600.
   Not in the configuration of OpenLiteSpeed: other users can read that.
4. Add this to `httpd_config.conf`:

    ```text
    module bogtrap {
      ls_enabled 1
      check 127.0.0.1:7001
      decoys 127.0.0.1:7000
      proxykey /etc/bogtrap/proxy.key
      prefix ops-archive
      timeout 50
    }
    ```

5. `sudo /usr/local/lsws/bin/lswsctrl restart`

The values only count in the server configuration, not in that of a website. When you change the
path in the settings of the gate, change `prefix` too.

## How it behaves

- A process of OpenLiteSpeed serves all its visitors from one thread, so it waits 50 ms at most for
  the gate. After three failures in a row it lets everybody in for five seconds, then tries again.
- The decoys do not hold up other visitors, however slowly they drip.
- The cache of LiteSpeed does not skip the check. A page from the cache can keep the `Link` header
  for a while after you remove the module.
- If the file of the module is missing, OpenLiteSpeed starts without it and says so in its log.

The module is under the GPL 3, as the interface of OpenLiteSpeed is. The rest of Bogtrap is MIT.
