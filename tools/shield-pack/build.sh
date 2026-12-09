#!/usr/bin/env bash
# Makes Shield's data pack, the folder that ships beside the program as
# `shield/`:
#
#   resources.json   uBlock Origin's scriptlets and stand-in resources
#   lists/<id>.txt   today's copy of every filter list in the catalog
#   consent/         DuckDuckGo's autoconsent: answers cookie boxes (D-143)
#   README.txt       where it all comes from, and under which licences
#
#   tools/shield-pack/build.sh <output folder>
#
# Needs git, node, curl, tar and cargo. uBlock Origin is taken at the
# release named in UBLOCK_REF; set UBLOCK_DIR to use a checkout that is
# already there. autoconsent is taken from npm at the version in
# AUTOCONSENT_REF, and only if its checksum is the one written there.
set -euo pipefail
cd "$(dirname "$0")/../.."
out=${1:?usage: tools/shield-pack/build.sh <output folder>}
ref=$(tr -d '[:space:]' < tools/shield-pack/UBLOCK_REF)
ubo=${UBLOCK_DIR:-target/shield-pack-src/uBlock-$ref}

if [ ! -f "$ubo/src/js/resources/scriptlets.js" ]; then
  rm -rf "$ubo"
  git -c advice.detachedHead=false clone --quiet --depth 1 --branch "$ref" https://github.com/gorhill/uBlock "$ubo"
fi

mkdir -p "$out/lists"
node tools/shield-pack/resources.mjs "$ubo" "$out/resources.json"

read -r ac_version ac_sum < tools/shield-pack/AUTOCONSENT_REF
ac=target/shield-pack-src/autoconsent-$ac_version
if [ ! -f "$ac/package/package.json" ]; then
  rm -rf "$ac" && mkdir -p "$ac"
  curl -fsSL --retry 3 -o "$ac/package.tgz" "https://registry.npmjs.org/@duckduckgo/autoconsent/-/autoconsent-$ac_version.tgz"
  got="sha512-$(openssl dgst -sha512 -binary "$ac/package.tgz" | base64 -w0)"
  if [ "$got" != "$ac_sum" ]; then
    echo "autoconsent $ac_version: the checksum is $got, not the one in AUTOCONSENT_REF" >&2
    exit 1
  fi
  tar -xzf "$ac/package.tgz" -C "$ac"
fi
node tools/shield-pack/consent.mjs "$ac/package" "$out/consent"
cargo run --quiet -p skanpro-shield --example fetch-lists -- "$out"

cat > "$out/README.txt" <<TEXT
SKANPro Shield data pack, made $(date -u +%Y-%m-%d).

This folder is data from other projects. It ships beside SKANPro, is not
part of the program, and stays under its authors' licences:

resources.json
  Generated from uBlock Origin $ref (https://github.com/gorhill/uBlock),
  files src/js/resources and src/web_accessible_resources.
  Licence: GNU General Public License v3.

consent/
  engine.js is dist/autoconsent.playwright.js of DuckDuckGo's autoconsent
  $ac_version (https://github.com/duckduckgo/autoconsent), unchanged;
  rules.json is a reduced copy of its rules/rules.json (the rules that can
  answer "accept all"). Licence: Mozilla Public License 2.0 (consent/LICENSE).

lists/
  Filter lists as published by their maintainers; each file's first lines
  name its title, home and licence.
  - uBlock filters (ublock-*): https://github.com/uBlockOrigin/uAssets, GPLv3
  - EasyList, EasyPrivacy, EasyList cookie and annoyance lists:
    https://easylist.to, GPLv3 or CC BY-SA 3.0
  - Peter Lowe's ad and tracking server list: https://pgl.yoyo.org/adservers/
  - ABPVN (Vietnamese sites): https://abpvn.com

SKANPro refreshes the lists by itself; the copies here are what a first
start uses until then.
TEXT
du -sh "$out" | cut -f1
