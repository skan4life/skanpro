#!/usr/bin/env python3
"""The test pages for the smoke tests.

    python3 tools/ci/serve.py PORT FOLDER

Serves FOLDER on http://127.0.0.1:PORT, and on 127.0.0.2 to 127.0.0.5 as
well: four more sites for the Shield checks. (They cannot use 127.0.0.1 or
localhost: the filter lists themselves switch their general rules off
there.) Names that end in .localhost lead here too, which gives the checks
one site with several hosts (a.shield.localhost, b.shield.localhost, ...):
browsers take such names for this machine without asking anybody, and try
::1 first, so that address is served as well where the machine has it.
Two addresses are not files: /go?to=ADDRESS answers with a redirect to
ADDRESS, and /routed/data with a line of text (what the page
www/routed/index.html asks for).
"""
import functools
import http.server
import socket
import sys
import threading
import urllib.parse

HOSTS = ["127.0.0.1", "127.0.0.2", "127.0.0.3", "127.0.0.4", "127.0.0.5"]


class Handler(http.server.SimpleHTTPRequestHandler):
    # Said here, not looked up: on Windows the lookup asks the registry, and
    # a worker's script that arrives as text/plain is refused.
    extensions_map = {
        ".html": "text/html; charset=utf-8",
        ".js": "text/javascript",
        ".json": "application/json",
        ".png": "image/png",
        "": "application/octet-stream",
    }

    def do_GET(self):
        parts = urllib.parse.urlsplit(self.path)
        if parts.path == "/go":
            to = urllib.parse.parse_qs(parts.query).get("to", ["/"])[0]
            self.send_response(302)
            self.send_header("Location", to)
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        if parts.path == "/routed/data":
            body = b"routed data\n"
            self.send_response(200)
            self.send_header("Content-Type", "text/plain; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        super().do_GET()

    def end_headers(self):
        # Every visit is a fresh one: what a test sees must not depend on
        # what an earlier test left in the browser's cache.
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def log_message(self, *args):
        pass


class Server6(http.server.ThreadingHTTPServer):
    address_family = socket.AF_INET6


def main():
    port, folder = int(sys.argv[1]), sys.argv[2]
    handler = functools.partial(Handler, directory=folder)
    servers = [http.server.ThreadingHTTPServer((host, port), handler) for host in HOSTS]
    try:
        servers.append(Server6(("::1", port), handler))
    except OSError:
        # No such address here: the names are reached over 127.0.0.1, a
        # moment later.
        pass
    for server in servers[1:]:
        threading.Thread(target=server.serve_forever, daemon=True).start()
    servers[0].serve_forever()


if __name__ == "__main__":
    main()
