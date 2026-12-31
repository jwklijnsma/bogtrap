# Plesk

Protects all websites on the server. For Plesk Obsidian on Linux.

!!! warning "Not tried inside Plesk yet"
    The pages and the installer are tested, with Plesk imitated. Use a test server first.

## Install

```bash
plesk bin extension --install bogtrap-plesk-X.Y.Z.zip
```

This builds the Apache module, for which it installs `apache2-dev` or `httpd-devel`.

## Use

**Bogtrap** in the menu of the administrator has two tabs: who was caught, and the settings. Start
with **Block caught visitors** off, and look at the list for a few days.

- **nginx in front of Apache**: files that nginx sends itself are not checked. Websites with *Proxy
  mode* off do not go through Apache at all, and are not protected.
- The path of the decoys counts for every website on the server. Choose one no customer uses.
- `/.env` on every website is a decoy too.

## Remove

```bash
plesk bin extension --uninstall bogtrap
```
