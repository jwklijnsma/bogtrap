# DirectAdmin

Protects all websites on the server. Works with the web servers `apache`, `nginx`, `nginx_apache`
and `openlitespeed` of CustomBuild, not with LiteSpeed Enterprise. OpenLiteSpeed needs
DirectAdmin 1.690 or newer.

Tried in DirectAdmin 1.718 with OpenLiteSpeed 1.9.6. With Apache it is only tested with DirectAdmin
imitated, so use a test server first.

## Install

1. In DirectAdmin as admin: **Plugin Manager**, add `bogtrap.tar.gz`, and install it.
   Keep that file name: DirectAdmin names the plugin after it.
2. If the output says so, run this once as root:

    ```bash
    /usr/local/directadmin/plugins/bogtrap/host/setup.sh --panel directadmin
    ```

With Apache it adds `extra/bogtrap.conf` to `httpd-includes.conf`, which CustomBuild leaves alone. After a new
Apache **version line** (2.4 to 2.6), run the setup again.

With OpenLiteSpeed it adds `conf.d/bogtrap.conf`, also in `custombuild/custom`, and a ready-made
module. No website is changed and nothing is compiled. CustomBuild removes the module when it
updates OpenLiteSpeed: the websites go on without the check, and within about an hour
`bogtrap-apply.timer` puts it back.

With `nginx` alone there is no module, because DirectAdmin builds its nginx without support for them
and one would keep nginx from starting after an update. Every website gets the decoys and the `Link`
header, through the template `cust_nginx.CUSTOM.4.post`, and nginx gets the blocked addresses as
`deny` lines. So Bogtrap sees who opens a decoy, but not an attack tool that stays on the normal
pages, and a block takes up to half a minute. This comes with one `rewrite_confs`.

A new installation **only watches**. Nobody is blocked until you turn that on.

## Use

**Bogtrap** in the menu of the admin shows who was caught, and lets you block, unblock and change
the settings. Look at the list for a few days, then turn on **Block caught visitors**.

- The path of the decoys counts for every website on the server. Choose one no customer uses.
- `/.env` on every website is a decoy too. A real one that a customer left there is no longer readable.
- Behind a CDN, set up `mod_remoteip` first (in OpenLiteSpeed: **Use Client IP in Header** with
  trusted addresses), or you block the CDN.
- Only the user `admin` can open the page. For other admins, give them read access:
  `setfacl -m u:name:r /etc/bogtrap/panel.token`

## Remove

Uninstall it in the Plugin Manager. If the service is still there, run
`/usr/local/lib/bogtrap/remove.sh` as root.
