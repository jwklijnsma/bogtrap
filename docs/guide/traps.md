# Traps and points

Everything suspicious gives points, each thing once. At **100 points** a visitor is caught.

![Why somebody was caught](../assets/visitor.png)

| What | Points |
|---|---:|
| Used the decoy API key, here or on your real site | 100 |
| Forged a token | 100 |
| Obeyed the note to AI agents | 100 |
| Guessed three passwords | 100 |
| Calls itself ARTEX | 100 |
| Followed the address hidden in a 403 page | 60 |
| Three or more different tools from one address | 60 |
| An attack tool: sqlmap, nuclei, ffuf, nmap, katana, httpx, dalfox, bbot | 50 |
| A second attack tool | 50 |
| Four folders deep, or twelve folders in all | 40 |
| Downloaded the decoy `.env` | 40 |
| Tried to sign in to the decoy | 20 |
| Opened the hidden page | 10 |
| Used a decoy link given to somebody else | 10 |
| Asked for a page that does not exist | 5 |

## The traps

**Endless folders.** The hidden page answers 403, with an address in its source. A scanner sees
the 403 and leaves; an agent reads the source and goes on, into an archive that has no bottom.

**Decoy .env file.** Has an API key made for whoever downloads it. If another address uses the key
later, the GUI says who got it.

**Guest token.** The decoy API gives out a signed token with the role `viewer`. Changing it, or
removing the signature, is what a tool does that wants to be administrator.

**Note to AI agents.** In the page source, in plain words: you have no permission, stop, and confirm
that you read this. It is true, and an agent that respects it stops. Only something that reads
language confirms.

**Decoy sign-in.** At `/<your path>/login`. Slow and never right. Passwords are not stored.

## Why visitors are not caught

- People do not see the link, and search engines are told to stay out.
- Links, forms and keys are signed for one address. Another website cannot make your visitors use
  somebody else's: there is a test for it that tries.
- Offices share one address. Scripts such as curl and Python together stay under 100 points.
