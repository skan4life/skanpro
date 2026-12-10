"""Make (or make again) a Chromium-style browser profile for the Windows
smoke test of following another browser (D-113).

Usage: python -I tools/ci/fake-browser.py SPEC.json

SPEC.json, written by smoke-windows.ps1:
  root    the browser's "User Data" folder; the profile is root/Default
  key     Local State's os_crypt.encrypted_key: base64 of "DPAPI" + the
          AES-256 key sealed by Windows for this person (the smoke test
          seals it; this script never sees the key in the clear)
  name    the profile's name, as the browser shows it
  bar     [[address, title], ...]: the bookmarks bar's links, in order
  logins  [[address, name, sealed password in hex], ...]: each password
          already "v10" + nonce + AES-GCM, as Chromium writes it
  visits  [[address, title, visits, unix seconds], ...]

Only the tables and columns SKANPro reads are made. Everything in the
profile is written anew each time, as the other browser would after a
change.
"""

import json
import os
import sqlite3
import sys


def chromium_time(unix_seconds):
    # Microseconds since 1601-01-01.
    return (int(unix_seconds) + 11644473600) * 1000000


def write_json(path, value):
    with open(path, "w", encoding="utf-8") as f:
        json.dump(value, f, ensure_ascii=False)


def fresh_db(path):
    for leftover in (path, path + "-journal", path + "-wal", path + "-shm"):
        if os.path.exists(leftover):
            os.remove(leftover)
    return sqlite3.connect(path)


def main():
    with open(sys.argv[1], encoding="utf-8") as f:
        spec = json.load(f)
    root = spec["root"]
    profile = os.path.join(root, "Default")
    os.makedirs(profile, exist_ok=True)

    write_json(
        os.path.join(root, "Local State"),
        {
            "os_crypt": {"encrypted_key": spec["key"]},
            "profile": {"info_cache": {"Default": {"name": spec["name"]}}},
        },
    )

    links = [
        {"type": "url", "id": str(i + 1), "name": title, "url": url}
        for i, (url, title) in enumerate(spec["bar"])
    ]
    # A folder on the bar: not a page, so never a pin.
    links.append({"type": "folder", "id": "90", "name": "Folder", "children": [
        {"type": "url", "id": "91", "name": "Inside", "url": "http://127.0.0.1:8017/long.html"}
    ]})
    write_json(
        os.path.join(profile, "Bookmarks"),
        {
            "checksum": "",
            "version": 1,
            "roots": {
                "bookmark_bar": {"type": "folder", "id": "1000", "name": "Bookmarks bar", "children": links},
                "other": {"type": "folder", "id": "1001", "name": "Other bookmarks", "children": []},
                "synced": {"type": "folder", "id": "1002", "name": "Mobile bookmarks", "children": []},
            },
        },
    )

    con = fresh_db(os.path.join(profile, "Login Data"))
    con.execute(
        "CREATE TABLE logins (origin_url VARCHAR NOT NULL, action_url VARCHAR, username_element VARCHAR,"
        " username_value VARCHAR, password_element VARCHAR, password_value BLOB, submit_element VARCHAR,"
        " signon_realm VARCHAR NOT NULL, date_created INTEGER NOT NULL, blacklisted_by_user INTEGER NOT NULL,"
        " scheme INTEGER NOT NULL, id INTEGER PRIMARY KEY AUTOINCREMENT, date_last_used INTEGER NOT NULL DEFAULT 0,"
        " date_password_modified INTEGER NOT NULL DEFAULT 0)"
    )
    for url, user, sealed in spec["logins"]:
        when = chromium_time(spec.get("now", 0))
        con.execute(
            "INSERT INTO logins (origin_url, signon_realm, username_value, password_value, blacklisted_by_user,"
            " date_created, date_last_used, date_password_modified, scheme) VALUES (?, ?, ?, ?, 0, ?, ?, ?, 0)",
            (url, url, user, bytes.fromhex(sealed), when, when, when),
        )
    con.commit()
    con.close()

    con = fresh_db(os.path.join(profile, "History"))
    con.execute(
        "CREATE TABLE urls (id INTEGER PRIMARY KEY AUTOINCREMENT, url LONGVARCHAR, title LONGVARCHAR,"
        " visit_count INTEGER DEFAULT 0 NOT NULL, typed_count INTEGER DEFAULT 0 NOT NULL,"
        " last_visit_time INTEGER NOT NULL, hidden INTEGER DEFAULT 0 NOT NULL)"
    )
    con.executemany(
        "INSERT INTO urls (url, title, visit_count, last_visit_time, hidden) VALUES (?, ?, ?, ?, 0)",
        [(url, title, count, chromium_time(at)) for url, title, count, at in spec["visits"]],
    )
    con.commit()
    con.close()
    print(f"made {profile}: {len(spec['bar'])} on the bar, {len(spec['logins'])} sign-ins, {len(spec['visits'])} pages")


if __name__ == "__main__":
    main()
