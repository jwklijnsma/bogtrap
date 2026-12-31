# Limits

- **It is not a firewall for your application.** It catches who takes the bait. An agent that goes
  straight for a real hole is not stopped. Keep patching.
- **It has not been measured against every agent.** The traps are tested with a stand-in, not yet
  with a series of real ARTEX runs. [Test it](../guide/test.md) with your own.
- **Names prove little.** ARTEX and its tools can send any User-Agent. The names Bogtrap knows were
  reported by others, and most were never confirmed. The decoys are what counts.
- **An address is not a person.** An attacker can take another one. A caught address behind a shared
  connection keeps out everybody who uses it, until the block ends.
- **Anybody who reads this knows the traps.** Choose your own path.
- **The panel plugins were not tried inside a panel yet.** Their pages and their installer are tested,
  with DirectAdmin and Plesk imitated. Try them on a server that may break first.
- **One gate.** It keeps who is caught in memory and in a file, so run one.
- **HTTP only.** No decoys for SSH, databases or cloud keys.
- **No striking back, on purpose.** tarpits.ai also has traps that fill the agent's disk or memory,
  or run something on its machine. Bogtrap does not: the machine can belong to somebody else, and
  damaging it can be a crime for you.
- **Laravel for Rust is a beta.** That is the GUI; the gate does not use it.

## What is stored

Of an ordinary visitor: nothing. Of a suspicious one, for a day: address, User-Agents, and
the requests to decoys. Of a caught one, the same, for the newest 2000. An address is personal data under the
GDPR; mention it in your privacy statement.
