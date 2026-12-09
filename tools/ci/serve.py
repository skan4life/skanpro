#!/usr/bin/env python3
"""The test pages for the smoke tests.

    python3 tools/ci/serve.py PORT FOLDER [LOG]

Serves FOLDER on http://127.0.0.1:PORT, and on 127.0.0.2 to 127.0.0.7 as
well: six more sites for the Shield checks. (They cannot use 127.0.0.1 or
localhost: the filter lists themselves switch their general rules off
there.) Names that end in .localhost lead here too, which gives the checks
one site with several hosts (a.shield.localhost, b.shield.localhost, ...):
browsers take such names for this machine without asking anybody, and try
::1 first, so that address is served as well where the machine has it.
Six addresses are not files: /go?to=ADDRESS answers with a redirect to
ADDRESS, /routed/data with a line of text (what the page
www/routed/index.html asks for), /download with a small file that the
site offers for keeping, not for showing, /store/detail/NAME/ID with
the test store's page of an extension (its packages are files, in
www/store), and /wallpaper/feed and /wallpaper/th with what Bing's feed
of its picture of the day and that picture would be (www/wallpaper.jpg).
/socket is a WebSocket that stays open, as a chat's does, and sends a
short message every second (www/chat.html listens to it). /big?mb=N&kbps=K
is a file of N MB to keep, the same bytes every time, served the way big
downloads are (its size, a validator, parts of it on request) at most K KB
a second on each connection, as many servers limit it; /big?mb=N&sum=1
answers with the SHA-256 of those N MB. A POST to /upload is a piece of a
file a page sends (www/upload.html): read, counted in the answer, not kept.

With LOG, every request that arrives is written to that file, a line each:
the time (milliseconds since 1970, the clock that Date.now() reads on a
page), the address it came in on, what was asked for and the answer's
status. A request that a test page calls failed and that is not in there
never reached this server.
"""
import base64
import functools
import hashlib
import html
import http.server
import json
import os
import socket
import sys
import threading
import time
import urllib.parse

# The big file is made of blocks of 64 KiB, each from its own number.
BLOCK = 64 * 1024
SUMS = {}
SUMS_LOCK = threading.Lock()


def block(k):
    return hashlib.sha256(b"skanpro %d" % k).digest() * (BLOCK // 32)


def big_bytes(start, end):
    """Bytes start..=end of the big file, block by block."""
    k = start // BLOCK
    while k * BLOCK <= end:
        data = block(k)
        lo = max(start - k * BLOCK, 0)
        hi = min(end - k * BLOCK + 1, BLOCK)
        yield data[lo:hi]
        k += 1


HOSTS = ["127.0.0.1", "127.0.0.2", "127.0.0.3", "127.0.0.4", "127.0.0.5", "127.0.0.6", "127.0.0.7"]
# The requests that arrived, when asked for.
LOG = None
LOG_LOCK = threading.Lock()


class Handler(http.server.SimpleHTTPRequestHandler):
    # Said here, not looked up: on Windows the lookup asks the registry, and
    # a worker's script that arrives as text/plain is refused.
    extensions_map = {
        ".html": "text/html; charset=utf-8",
        ".js": "text/javascript",
        ".json": "application/json",
        ".png": "image/png",
        ".webm": "video/webm",
        "": "application/octet-stream",
    }

    def do_POST(self):
        # A piece of a file a page sends (www/upload.html): read and
        # counted, nothing kept.
        parts = urllib.parse.urlsplit(self.path)
        length = int(self.headers.get("Content-Length") or 0)
        if parts.path != "/upload" or not 0 <= length <= 16 << 20:
            self.send_error(404)
            return
        left = length
        while left > 0:
            chunk = self.rfile.read(min(left, 1 << 16))
            if not chunk:
                break
            left -= len(chunk)
        body = b"%d" % (length - left)
        self.send_response(200)
        self.send_header("Content-Type", "text/plain")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        parts = urllib.parse.urlsplit(self.path)
        if parts.path == "/socket" and self.headers.get("Upgrade", "").lower() == "websocket":
            self.socket_ticks()
            return
        if parts.path == "/big":
            self.big(urllib.parse.parse_qs(parts.query))
            return
        if parts.path == "/go":
            to = urllib.parse.parse_qs(parts.query).get("to", ["/"])[0]
            self.send_response(302)
            self.send_header("Location", to)
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        if parts.path == "/download":
            body = b"SKANPro download test\n"
            self.send_response(200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Disposition", 'attachment; filename="skanpro-download-test.txt"')
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if parts.path.startswith("/store/detail/"):
            ident = html.escape(parts.path.rstrip("/").rsplit("/", 1)[-1])
            body = ("<!doctype html><meta charset=utf-8><title>Test store</title>"
                    "<h1>SKANPro test store</h1><p>Extension <code>%s</code></p>" % ident).encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        # Bing's picture of the day, as its feed tells of it (D-081): the
        # app is pointed here with --wallpaper-feed.
        if parts.path == "/wallpaper/feed":
            here = self.headers.get("Host", "127.0.0.1")
            body = json.dumps({"images": [{
                "startdate": "20261208", "enddate": "20261209",
                "urlbase": "/wallpaper/th?id=OHR.SKANProTest_ROW1",
                "copyright": "A landscape drawn for SKANPro's tests (\u00a9 SKANPro)",
                "copyrightlink": "http://%s/wallpaper/about" % here,
                "title": "Info"}]}).encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if parts.path == "/wallpaper/th":
            with open(os.path.join(self.directory, "wallpaper.jpg"), "rb") as f:
                body = f.read()
            self.send_response(200)
            self.send_header("Content-Type", "image/jpeg")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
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

    def socket_ticks(self):
        """A line to the page that stays open, as a chat's does: one short
        text message a second until the page goes away. What the page
        sends is never read."""
        key = self.headers.get("Sec-WebSocket-Key", "")
        accept = base64.b64encode(hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode("ascii")).digest()).decode("ascii")
        # Browsers take a switch of protocols only in HTTP/1.1.
        self.protocol_version = "HTTP/1.1"
        self.send_response(101)
        self.send_header("Upgrade", "websocket")
        self.send_header("Connection", "Upgrade")
        self.send_header("Sec-WebSocket-Accept", accept)
        self.end_headers()
        self.close_connection = True
        n = 0
        try:
            self.wfile.flush()
            while True:
                n += 1
                data = ("tick %d" % n).encode("ascii")
                # One unmasked text frame, short enough for a one-byte length.
                self.wfile.write(bytes([0x81, len(data)]) + data)
                self.wfile.flush()
                time.sleep(1)
        except OSError:
            pass

    def big(self, query):
        """A big file to keep, as download servers send one: its length,
        a validator, whole or a part of it (Range), at most kbps KB a
        second on this connection."""
        mb = max(1, min(int(query.get("mb", ["40"])[0]), 1024))
        total = mb * 1024 * 1024
        if query.get("sum"):
            with SUMS_LOCK:
                if mb not in SUMS:
                    digest = hashlib.sha256()
                    for piece in big_bytes(0, total - 1):
                        digest.update(piece)
                    SUMS[mb] = digest.hexdigest()
            body = SUMS[mb].encode("ascii")
            self.send_response(200)
            self.send_header("Content-Type", "text/plain")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        rate = max(64, int(query.get("kbps", ["4096"])[0])) * 1024
        start, end = 0, total - 1
        asked = self.headers.get("Range", "")
        ranged = asked.startswith("bytes=") and "," not in asked
        if ranged:
            first, _, last = asked[6:].partition("-")
            try:
                start = int(first)
                end = min(int(last), total - 1) if last else total - 1
            except ValueError:
                ranged, start, end = False, 0, total - 1
            if ranged and (start > end or start >= total):
                self.send_response(416)
                self.send_header("Content-Range", "bytes */%d" % total)
                self.send_header("Content-Length", "0")
                self.end_headers()
                return
        # Browsers split a download only over HTTP/1.1.
        self.protocol_version = "HTTP/1.1"
        self.send_response(206 if ranged else 200)
        self.send_header("Content-Type", "application/octet-stream")
        self.send_header("Content-Disposition", 'attachment; filename="skanpro-big-%d.bin"' % mb)
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("ETag", '"skanpro-big-%d"' % mb)
        self.send_header("Last-Modified", "Tue, 08 Dec 2026 12:00:00 GMT")
        if ranged:
            self.send_header("Content-Range", "bytes %d-%d/%d" % (start, end, total))
        self.send_header("Content-Length", str(end - start + 1))
        self.send_header("Connection", "close")
        self.end_headers()
        self.close_connection = True
        began = time.monotonic()
        sent = 0
        try:
            for piece in big_bytes(start, end):
                self.wfile.write(piece)
                sent += len(piece)
                ahead = sent / rate - (time.monotonic() - began)
                if ahead > 0:
                    time.sleep(ahead)
        except OSError:
            pass

    def end_headers(self):
        # Every visit is a fresh one: what a test sees must not depend on
        # what an earlier test left in the browser's cache.
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def log_request(self, code="-", size="-"):
        if LOG is not None:
            status = getattr(code, "value", code)
            line = "%d\t%s\t%s %s\t%s" % (time.time() * 1000, self.server.server_address[0], self.command, self.path, status)
            # Which part of a file was asked for, when only a part was.
            if self.headers.get("Range"):
                line += "\t" + self.headers.get("Range")
            line += "\n"
            with LOG_LOCK:
                LOG.write(line)
                LOG.flush()

    def log_message(self, *args):
        pass


class Server(http.server.ThreadingHTTPServer):
    # A page of the tests opens a dozen connections at once, and so do its
    # frames and workers; the queue for those not yet answered is 5 long
    # unless something else is said, and what does not fit is turned away.
    request_queue_size = 128


class Server6(Server):
    address_family = socket.AF_INET6


def main():
    global LOG
    port, folder = int(sys.argv[1]), sys.argv[2]
    if len(sys.argv) > 3:
        LOG = open(sys.argv[3], "a", encoding="utf-8")
    handler = functools.partial(Handler, directory=folder)
    servers = [Server((host, port), handler) for host in HOSTS]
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
