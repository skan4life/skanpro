#!/usr/bin/env python3
"""Makes the extension packages the tests install (D-079).

    python3 -I tools/dev/make-test-extensions.py

Writes, with a key made for the occasion and thrown away afterwards (only
the packages are kept, so the ids change each time this is run):

- crates/skanpro/src/ext/testdata/: packages for the unit tests (`tiny.crx`,
  `two-proofs.crx`: one more signature, by another key, ahead of the
  developer's; `old-key.crx`: signed with a 1024-bit key, as extensions
  made before about 2013 are, Google Translate among them) and `ids.json`
  (which id each one is). With `--unit`, only these are made.
- tools/ci/www/store/: a store on the test server for the Windows checks:
  the test extension in two versions (`crx/<id>.crx` = 1.0,
  `crx/<id>-1.1.crx`, which also asks for the downloads and so waits for
  the person's yes), the update service's answers for "no update"
  (`update/<id>.xml`) and for 1.1 (`update/<id>-1.1.xml`), and `id.txt`.
  The store's pages of an extension (`detail/<name>/<id>`) are made up by
  tools/ci/serve.py.
- A theme (D-082), with a picture for the new tab page and a frame picture
  but no frame colour: `testdata/theme.crx` (its id is "theme" in
  `ids.json`) and `store/crx/<id>.crx` with `store/theme-id.txt`. With
  `--theme`, only these are made, and the other packages and ids stay.

A package is a CRX3 file, as the Chrome Web Store serves them: "Cr24",
version 3, the header's length, the header (a protocol buffer with the
signatures and the extension's id) and the zip. Needs the `cryptography`
package.
"""
import hashlib
import io
import json
import pathlib
import struct
import sys
import zipfile
import zlib

from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import padding, rsa

ROOT = pathlib.Path(__file__).resolve().parents[2]
UNIT = ROOT / "crates" / "skanpro" / "src" / "ext" / "testdata"
STORE = ROOT / "tools" / "ci" / "www" / "store"
WHEN = (2026, 12, 9, 0, 0, 0)


def varint(n):
    out = bytearray()
    while True:
        byte = n & 0x7F
        n >>= 7
        if n:
            out.append(byte | 0x80)
        else:
            out.append(byte)
            return bytes(out)


def field(number, data):
    return varint(number << 3 | 2) + varint(len(data)) + data


def spki(key):
    return key.public_key().public_bytes(serialization.Encoding.DER, serialization.PublicFormat.SubjectPublicKeyInfo)


def ext_id(public):
    return "".join(chr(97 + (b >> 4)) + chr(97 + (b & 15)) for b in hashlib.sha256(public).digest()[:16])


def crx(archive, developer, others=()):
    public = spki(developer)
    signed = field(1, hashlib.sha256(public).digest()[:16])
    message = b"CRX3 SignedData\x00" + struct.pack("<I", len(signed)) + signed + archive
    proofs = b""
    for key in list(others) + [developer]:
        signature = key.sign(message, padding.PKCS1v15(), hashes.SHA256())
        proofs += field(2, field(1, spki(key)) + field(2, signature))
    header = proofs + field(10000, signed)
    return b"Cr24" + struct.pack("<II", 3, len(header)) + header + archive


def png(size, rgb):
    """A round dot of colour on a clear square."""
    rows = b""
    r = size / 2
    for y in range(size):
        rows += b"\x00"
        for x in range(size):
            inside = (x + 0.5 - r) ** 2 + (y + 0.5 - r) ** 2 <= (r - 0.5) ** 2
            rows += bytes(rgb) + (b"\xff" if inside else b"\x00")
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")


def zipped(files):
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w") as z:
        for name, data in files.items():
            info = zipfile.ZipInfo(name, WHEN)
            info.compress_type = zipfile.ZIP_STORED if name.endswith(".png") else zipfile.ZIP_DEFLATED
            info.external_attr = 0o644 << 16
            z.writestr(info, data)
    return buffer.getvalue()


def text(s):
    return s.encode("utf-8")


def tiny():
    """Small, with what a store's package has that a folder must not."""
    manifest = """{
  // Comments and a trailing comma: Chrome reads manifests that have them.
  "manifest_version": 3,
  "name": "__MSG_appName__",
  "description": "__MSG_appDesc__",
  "default_locale": "en",
  "version": "2.5.1",
  "icons": { "16": "img/16.png", "48": "img/48.png", "128": "img/128.png" },
  "action": { "default_popup": "popup.html" },
  "options_page": "options.html",
  "permissions": ["storage", "tabs", "clipboardWrite"],
  "host_permissions": ["https://*.example.com/*", "https://news.example.org/*"],
}
"""
    return zipped({
        "manifest.json": text(manifest),
        "_locales/en/messages.json": text(json.dumps({"appName": {"message": "Tiny Test"}, "appDesc": {"message": "A tiny extension for tests."}})),
        "_locales/vi/messages.json": text(json.dumps({"APPNAME": {"message": "Thử nhỏ"}, "appDesc": {"message": "Một tiện ích nhỏ để thử."}})),
        "_metadata/verified_contents.json": text("[]"),
        "popup.html": text("<!doctype html><title>Tiny</title><p>Tiny</p>"),
        "options.html": text("<!doctype html><title>Tiny options</title>"),
        "js/deep/popup.js": text("console.log('tiny');\n" * 40),
        "img/16.png": png(16, (200, 40, 40)),
        "img/48.png": png(48, (200, 40, 40)),
        "img/128.png": png(128, (200, 40, 40)),
    })


CONTENT = """// Runs in every page, in the extension's own world.
document.documentElement.dataset.skanproTestExt = chrome.runtime.getManifest().version;
// Which tab answers: its address, and whether it is the one shown.
chrome.runtime.onMessage.addListener((message, sender, reply) => {
  if (message === 'where') reply(location.href + ' ' + document.visibilityState);
});
"""

MAIN = """// Runs in every page, in the page's own world.
document.documentElement.dataset.skanproTestExtMain = '1';
"""

BACKGROUND = """chrome.runtime.onInstalled.addListener(async (details) => {
  const { installs = 0 } = await chrome.storage.local.get('installs');
  await chrome.storage.local.set({ installs: installs + 1, reason: details.reason, version: chrome.runtime.getManifest().version });
});
"""

POPUP_HTML = """<!doctype html>
<meta charset="utf-8">
<title>Test popup</title>
<style>body { width: 340px; min-height: 160px; margin: 0; padding: 14px; font: 14px system-ui; background: #fff8e8 }</style>
<h1 style="font-size:16px;margin:0 0 8px">SKANPro test extension VERSION</h1>
<pre id="out" style="white-space:pre-wrap;font-size:11px">...</pre>
<script src="popup.js"></script>
"""

POPUP_JS = """(async () => {
  const out = { shim: typeof window.__skanproExtShim };
  const urls = (tabs) => (tabs || []).map((t) => t.url);
  try {
    const active = await chrome.tabs.query({ active: true, currentWindow: true });
    out.activeCurrent = urls(active);
    out.activeFocused = urls(await chrome.tabs.query({ active: true, lastFocusedWindow: true }));
    out.all = (await chrome.tabs.query({})).length;
    const me = await chrome.tabs.getCurrent();
    out.current = me ? me.url : null;
    const win = await chrome.windows.getCurrent();
    out.window = active[0] ? win.id === active[0].windowId : null;
    out.where = active[0] ? await chrome.tabs.sendMessage(active[0].id, 'where') : null;
  } catch (e) {
    out.error = String(e && e.message || e);
  }
  out.storage = await chrome.storage.local.get(null);
  document.getElementById('out').textContent = JSON.stringify(out, null, 1);
  window.__skanproTestResult = JSON.stringify(out);
})();
"""


def test_extension(version, colour, more=()):
    manifest = {
        "manifest_version": 3,
        "name": "__MSG_name__",
        "description": "__MSG_description__",
        "default_locale": "en",
        "version": version,
        "icons": {"16": "icon16.png", "48": "icon48.png", "128": "icon128.png"},
        "action": {"default_popup": "popup.html", "default_title": "SKANPro test"},
        "options_ui": {"page": "options.html", "open_in_tab": True},
        "background": {"service_worker": "bg.js"},
        "permissions": ["storage", "tabs", *more],
        "host_permissions": ["<all_urls>"],
        "content_scripts": [
            {"matches": ["<all_urls>"], "js": ["content.js"], "run_at": "document_start"},
            {"matches": ["<all_urls>"], "js": ["main.js"], "run_at": "document_start", "world": "MAIN"},
        ],
    }
    return zipped({
        "manifest.json": text(json.dumps(manifest, indent=1)),
        "_locales/en/messages.json": text(json.dumps({"name": {"message": "SKANPro Test Extension"}, "description": {"message": "Checks extensions in SKANPro."}})),
        "_locales/vi/messages.json": text(json.dumps({"name": {"message": "Tiện ích thử của SKANPro"}, "description": {"message": "Kiểm tra tiện ích trong SKANPro."}})),
        "_metadata/verified_contents.json": text("[]"),
        "bg.js": text(BACKGROUND),
        "content.js": text(CONTENT),
        "main.js": text(MAIN),
        "popup.html": text(POPUP_HTML.replace("VERSION", version)),
        "popup.js": text(POPUP_JS),
        "options.html": text("<!doctype html><meta charset=utf-8><title>Test options</title><p>Options of the SKANPro test extension</p>"),
        "icon16.png": png(16, colour),
        "icon48.png": png(48, colour),
        "icon128.png": png(128, colour),
    })


def picture(width, height, rows):
    """An opaque PNG whose every row is one colour: `rows(y)` gives it."""
    raw = b"".join(b"\x00" + bytes(rows(y)) * width for y in range(height))
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")


def sunset(y, height=360):
    """Sky from violet to orange, then a dark band of hills."""
    if y >= height * 3 // 4:
        return (40, 30, 60)
    t = y / (height * 3 / 4)
    top, bottom = (70, 60, 140), (250, 150, 90)
    return tuple(round(a + (b - a) * t) for a, b in zip(top, bottom))


def theme():
    """A theme as the store has them: colours for some parts, pictures for
    others (the frame's colour must come from its picture)."""
    manifest = {
        "manifest_version": 3,
        "name": "SKANPro Test Theme",
        "version": "1.0",
        "theme": {
            "images": {"theme_frame": "images/frame.png", "theme_ntp_background": "images/ntp.png"},
            "colors": {
                "toolbar": [232, 240, 254],
                "bookmark_text": [32, 33, 36],
                "tab_background_text": [255, 255, 255],
                "ntp_background": [40, 30, 60],
                "ntp_text": [255, 255, 255],
            },
            "properties": {"ntp_background_alignment": "bottom", "ntp_background_repeat": "no-repeat"},
        },
    }
    return zipped({
        "manifest.json": text(json.dumps(manifest, indent=1)),
        "_metadata/verified_contents.json": text("[]"),
        "images/frame.png": picture(600, 120, lambda y: (26, 115, 232)),
        "images/ntp.png": picture(1200, 360, sunset),
    })


def make_theme(ids):
    designer = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    (UNIT / "theme.crx").write_bytes(crx(theme(), designer))
    ids["theme"] = ext_id(spki(designer))
    (UNIT / "ids.json").write_text(json.dumps(ids, indent=1) + "\n")
    print("unit theme:", ids["theme"])
    store_designer = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    app = ext_id(spki(store_designer))
    (STORE / "crx").mkdir(parents=True, exist_ok=True)
    old = STORE / "theme-id.txt"
    if old.exists():
        stale = STORE / "crx" / (old.read_text().strip() + ".crx")
        if stale.exists():
            stale.unlink()
    (STORE / "crx" / f"{app}.crx").write_bytes(crx(theme(), store_designer))
    old.write_text(app + "\n")
    print("store theme:", app)


def answer(app, version, codebase):
    if version is None:
        check = '<updatecheck status="noupdate"/>'
    else:
        check = f'<updatecheck codebase="{codebase}" fp="1.x" hash_sha256="" protected="0" size="0" status="ok" version="{version}"/>'
    return f'<?xml version="1.0" encoding="UTF-8"?><gupdate xmlns="http://www.google.com/update2/response" protocol="2.0" server="prod"><daystart elapsed_days="7000" elapsed_seconds="1"/><app appid="{app}" cohort="1::" status="ok">{check}</app></gupdate>'


def main():
    if "--theme" in sys.argv[1:]:
        make_theme(json.loads((UNIT / "ids.json").read_text()))
        return
    developer = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    other = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    UNIT.mkdir(parents=True, exist_ok=True)
    archive = tiny()
    (UNIT / "tiny.crx").write_bytes(crx(archive, developer))
    (UNIT / "two-proofs.crx").write_bytes(crx(archive, developer, [other]))
    old = rsa.generate_private_key(public_exponent=65537, key_size=1024)
    (UNIT / "old-key.crx").write_bytes(crx(archive, old))
    ids = {"tiny": ext_id(spki(developer)), "other": ext_id(spki(other)), "old": ext_id(spki(old))}
    (UNIT / "ids.json").write_text(json.dumps(ids, indent=1) + "\n")
    print("unit:", ids)
    if "--unit" in sys.argv[1:]:
        return

    tester = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    app = ext_id(spki(tester))
    for folder in ["crx", "update"]:
        (STORE / folder).mkdir(parents=True, exist_ok=True)
        for old in (STORE / folder).iterdir():
            old.unlink()
    (STORE / "crx" / f"{app}.crx").write_bytes(crx(test_extension("1.0", (40, 110, 220)), tester))
    # 1.1 asks for one thing more (the downloads): it waits for a yes.
    (STORE / "crx" / f"{app}-1.1.crx").write_bytes(crx(test_extension("1.1", (40, 170, 90), ["downloads"]), tester))
    (STORE / "update" / f"{app}.xml").write_text(answer(app, None, ""))
    (STORE / "update" / f"{app}-1.1.xml").write_text(answer(app, "1.1", f"http://127.0.0.1:8017/store/crx/{app}-1.1.crx"))
    (STORE / "id.txt").write_text(app + "\n")
    print("store:", app)
    make_theme(ids)


if __name__ == "__main__":
    main()
