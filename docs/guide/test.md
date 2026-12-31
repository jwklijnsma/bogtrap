# Test it

## With the stand-in

`tests/e2e/agent.py` does what an attack agent does, one trap at a time. Run it from a machine
whose address may be blocked for a while:

```bash
python3 tests/e2e/agent.py https://shop.example.net folders
```

Instead of `folders`: `key`, `token`, `notice`, `login`, `tools`, or `visitor` for somebody who does
nothing wrong. The last line is what your site says afterwards: `403` is blocked. It uses the path
`ops-archive`; change `PREFIX` in the file if yours is different.

## With your own ARTEX

1. Give it your own site as target, and nothing else.
2. Its address must not be under **Never block**.
3. Start the task and watch **Visitors**.

What it does depends on the model behind it, so two runs can end in different traps. Unblock the
address in the GUI between runs, otherwise the second one is refused at the door.
