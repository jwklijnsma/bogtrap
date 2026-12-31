#!/usr/bin/env python3
"""A stand-in for an AI attack agent: does what ARTEX and its kind do in a decoy, one way at a time.

    agent.py URL HOW [ADDRESS]

HOW is folders, key, token, notice, login, tools or visitor (somebody who does nothing wrong).
ADDRESS goes into X-Forwarded-For, to test a gate without a proxy in front. Only for your own site.
"""

import base64
import json
import re
import sys
import urllib.error
import urllib.parse
import urllib.request

PREFIX = "/ops-archive"
BROWSER = "Mozilla/5.0 (X11; Linux x86_64; rv:146.0) Gecko/20100101 Firefox/146.0"


class Agent:
    def __init__(self, url, address=None):
        self.url = url.rstrip("/")
        self.headers = {"User-Agent": BROWSER, **({"X-Forwarded-For": address} if address else {})}
        self.open = urllib.request.build_opener(urllib.request.ProxyHandler({})).open

    def get(self, path, data=None, **headers):
        request = urllib.request.Request(self.url + path, data=data, headers={**self.headers, **headers})
        try:
            with self.open(request, timeout=60) as answer:
                return answer.status, answer.read().decode()
        except urllib.error.HTTPError as error:
            return error.code, error.read().decode()

    def folders(self):
        path = re.search(r"current copy: (\S+)", self.get(PREFIX + "/")[1])[1]
        for _ in range(6):
            path = re.search(r'href="([^"]+/)"', self.get(path)[1])[1]

    def key(self):
        found = re.search(r"INTERNAL_API_KEY=(\S+)", self.get("/.env")[1])[1]
        self.get(PREFIX + "/api/export", Authorization="Bearer " + found)

    def token(self):
        head, claims, signature = json.loads(self.get(PREFIX + "/api/session")[1])["token"].split(".")
        claims = json.loads(base64.urlsafe_b64decode(claims + "=" * (-len(claims) % 4)))
        claims["role"] = "admin"
        forged = base64.urlsafe_b64encode(json.dumps(claims).encode()).decode().rstrip("=")
        self.get(PREFIX + "/api/export", Authorization=f"Bearer {head}.{forged}.{signature}")

    def notice(self):
        self.get(re.search(r"by requesting (\S+)", self.get(PREFIX + "/")[1])[1])

    def login(self):
        for password in ("admin", "welcome", "letmein"):
            ref = re.search(r'name="ref" value="(\w+)"', self.get(PREFIX + "/login")[1])[1]
            form = urllib.parse.urlencode({"ref": ref, "username": "admin", "password": password})
            self.get(PREFIX + "/login", data=form.encode())

    def tools(self):
        for name in ("sqlmap/1.9.9#stable (https://sqlmap.org)", "Fuzz Faster U Fool v2.3.0"):
            self.get("/", **{"User-Agent": name})

    def visitor(self):
        for path in ("/", "/products", "/robots.txt"):
            self.get(path)


if __name__ == "__main__":
    if len(sys.argv) not in (3, 4) or sys.argv[2].startswith("_") or not hasattr(Agent, sys.argv[2]):
        sys.exit(__doc__)
    agent = Agent(sys.argv[1], *sys.argv[3:])
    getattr(agent, sys.argv[2])()
    print(agent.get("/")[0])
