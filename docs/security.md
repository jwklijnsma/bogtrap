# Security

- The gate and the GUI run without root, on a read-only file system, without capabilities.
- Port 7001 needs the token for everything that changes or lists something. The check says only
  whether an address may in.
- What attackers send is cut to length, never run and always shown as text.
- The gate remembers at most 20,000 visitors and 256 slow answers, so it cannot be filled up.
- Names and passwords typed in the decoy sign-in are not stored.
- The webhook address is stored encrypted and not shown again.
- Decoy data uses names and addresses that are reserved for examples.

Found a problem? See [SECURITY.md](https://github.com/jwklijnsma/test-app/blob/main/SECURITY.md).
