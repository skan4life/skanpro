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
short message every second (www/chat.html listens to it). A POST to
/upload is a piece of a file a page sends (www/upload.html): read, counted
in the answer, not kept. /cookies/signin signs a visitor in (a cookie only
the server sees) and has the page pile up cookies of its own until they
are too big, as sites' measurement scripts do; /cookies/fat then answers
as nginx does by default when the Cookie line is longer than 8 KB (400,
"Request Header Or Cookie Too Large"), and otherwise says in its title
whether the visitor is still signed in (D-145).
A POST to /feedback stands in for the feedback relay (D-190,
tools/feedback/worker.js): the form is read as the relay reads it and
answered as the relay answers; GET /feedback/last says what the last one
held (the length of the words, the pictures' kinds and sizes, whether the
system line came), never the words themselves.

With LOG, every request that arrives is written to that file, a line each:
the time (milliseconds since 1970, the clock that Date.now() reads on a
page), the address it came in on, what was asked for and the answer's
status. A request that a test page calls failed and that is not in there
never reached this server.
"""
import base64
import email.parser
import email.policy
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

HOSTS = ["127.0.0.1", "127.0.0.2", "127.0.0.3", "127.0.0.4", "127.0.0.5", "127.0.0.6", "127.0.0.7"]
# The requests that arrived, when asked for.
LOG = None
LOG_LOCK = threading.Lock()
# What the last feedback form held (see /feedback/last).
FEEDBACK = {"count": 0}


class Handler(http.server.SimpleHTTPRequestHandler):
    # Said here, not looked up: on Windows the lookup asks the registry, and
    # a worker's script that arrives as text/plain is refused.
    extensions_map = {
        ".html": "text/html; charset=utf-8",
        ".js": "text/javascript",
        ".json": "application/json",
        ".png": "image/png",
        ".jpg": "image/jpeg",
        ".webm": "video/webm",
        "": "application/octet-stream",
    }

    def cookies(self, path):
        sent = self.headers.get("Cookie", "")
        cookie = "Set-Cookie"
        if path == "/cookies/signin":
            # Fourteen cookies of 700 bytes from the page's own script: a
            # Cookie line of about 10 KB, more than nginx takes.
            body = (
                "<!doctype html><title>Cookies: signing in</title><script>"
                "for (var i = 0; i < 14; i++) document.cookie = '_ab_' + i + '=' + 'x'.repeat(700) + '; path=/; max-age=3600';"
                "setTimeout(function () { location.href = '/cookies/fat'; }, 100);"
                "</script>"
            ).encode()
            self.send_response(200)
            self.send_header(cookie, "signin=yes; Path=/; HttpOnly; Max-Age=3600")
        elif len(sent) > 8 * 1024:
            body = b"<html><head><title>400 Request Header Or Cookie Too Large</title></head><body><center><h1>400 Bad Request</h1></center><center>Request Header Or Cookie Too Large</center><hr><center>nginx</center></body></html>"
            self.send_response(400)
        else:
            signed = "signed in" if "signin=yes" in sent else "signed out"
            body = ("<!doctype html><title>Cookies: fine, %s</title><p>%d bytes of cookies" % (signed, len(sent))).encode()
            self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def sp_message(self):
        # Sourcepoint's first question about cookies, as it looks inside its
        # frame (www/consent-frame.html): its buttons carry the classes
        # that say which choice they are; pressing one tells the page.
        body = (
            "<!doctype html><meta charset=utf-8><title>SP message</title>"
            "<style>body{font:16px sans-serif;margin:16px}button{font-size:16px;margin-right:10px;padding:8px 14px}</style>"
            "<div class=message-container><p>We and our partners use cookies.</p>"
            "<button class='message-component message-button sp_choice_type_12' data-choice=12>Settings</button>"
            "<button class='message-component message-button sp_choice_type_13' data-choice=13>Reject all</button>"
            "<button class='message-component message-button sp_choice_type_11' data-choice=11>Accept all</button></div>"
            "<script>var said={11:'accepted',12:'settings',13:'rejected'};"
            "document.querySelectorAll('button').forEach(function(b){b.onclick=function(){parent.postMessage('sp:'+said[b.dataset.choice],'*');};});</script>"
        ).encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def feedback(self, length):
        body = self.rfile.read(length)
        kind = self.headers.get("Content-Type", "")
        said = {"count": FEEDBACK["count"] + 1, "bytes": length, "pictures": [], "agent": self.headers.get("X-SKANPro", "")}
        status, answer = 200, {"ok": True, "id": "test", "queued": False}
        if not kind.startswith("multipart/form-data"):
            status, answer = 415, {"ok": False, "error": "bad"}
        else:
            form = email.parser.BytesParser(policy=email.policy.HTTP).parsebytes(b"Content-Type: " + kind.encode() + b"\r\n\r\n" + body)
            for part in form.iter_parts():
                name = part.get_param("name", header="content-disposition")
                value = part.get_payload(decode=True) or b""
                if name == "meta":
                    meta = json.loads(value)
                    said["words"] = len(meta.get("message", ""))
                    said["contact"] = len(meta.get("contact", ""))
                    said["system"] = meta.get("system") is not None
                elif name == "image":
                    head, _, data = value.decode("ascii").partition(",")
                    picture = base64.b64decode(data)
                    said["pictures"].append({"type": head[5:].split(";")[0], "bytes": len(picture), "png": picture[:4] == b"\x89PNG", "jpeg": picture[:2] == b"\xff\xd8"})
        FEEDBACK.clear()
        FEEDBACK.update(said)
        out = json.dumps(answer).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(out)))
        self.end_headers()
        self.wfile.write(out)

    def do_POST(self):
        parts = urllib.parse.urlsplit(self.path)
        length = int(self.headers.get("Content-Length") or 0)
        if parts.path == "/feedback" and 0 <= length <= 12 << 20:
            self.feedback(length)
            return
        # A piece of a file a page sends (www/upload.html): read and
        # counted, nothing kept.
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
        if parts.path in ("/cookies/signin", "/cookies/fat"):
            self.cookies(parts.path)
            return
        if parts.path == "/index.html" and "message_id" in urllib.parse.parse_qs(parts.query):
            self.sp_message()
            return
        if parts.path == "/socket" and self.headers.get("Upgrade", "").lower() == "websocket":
            self.socket_ticks()
            return
        if parts.path == "/feedback/last":
            out = json.dumps(FEEDBACK).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(out)))
            self.end_headers()
            self.wfile.write(out)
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

    def end_headers(self):
        # Every visit is a fresh one: what a test sees must not depend on
        # what an earlier test left in the browser's cache. Except the pages
        # of the back/forward check (tools/ci/measure-load.ps1): a browser
        # keeps no page sent with no-store in its back/forward cache.
        if self.path.split("?")[0].startswith("/bf-"):
            self.send_header("Cache-Control", "no-cache")
        else:
            self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def log_request(self, code="-", size="-"):
        if LOG is not None:
            status = getattr(code, "value", code)
            line = "%d\t%s\t%s %s\t%s" % (time.time() * 1000, self.server.server_address[0], self.command, self.path, status)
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
