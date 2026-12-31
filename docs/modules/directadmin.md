# DirectAdmin

Protects all websites on the server. Works with the web servers `apache` and `nginx_apache` of
CustomBuild, not with nginx alone, LiteSpeed or OpenLiteSpeed.

!!! warning "Not tried inside DirectAdmin yet"
    The page and the installer are tested, with DirectAdmin imitated. Use a test server first.

## Install

1. In DirectAdmin as admin: **Plugin Manager**, add `bogtrap-directadmin-*.tar.gz`, and install it.
2. If the output says so, run this once as root:

    ```bash
    /usr/local/directadmin/plugins/bogtrap/host/setup.sh --panel directadmin
    ```

It adds `extra/bogtrap.conf` to `httpd-includes.conf`, which CustomBuild leaves alone. After a new
Apache **version line** (2.4 to 2.6), run the setup again.

## Use

**Bogtrap** in the menu of the admin shows who was caught, and lets you block, unblock and change
the settings. Start with **Block caught visitors** off, and look at the list for a few days.

- The path of the decoys counts for every website on the server. Choose one no customer uses.
- `/.env` on every website is a decoy too. A real one that a customer left there is no longer readable.
- Behind a CDN, set up `mod_remoteip` first, or you block the CDN.
- Only the user `admin` can open the page. For other admins, give them read access:
  `setfacl -m u:name:r /etc/bogtrap/panel.token`

## Remove

Uninstall it in the Plugin Manager. If the service is still there, run
`/usr/local/lib/bogtrap/remove.sh` as root.
