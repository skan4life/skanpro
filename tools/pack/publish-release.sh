#!/usr/bin/env bash
# Publishes a SKANPro release (D-078) where every installed SKANPro looks
# for updates: the public repository skan4life/skanpro-releases, whose
# files GitHub serves at raw.githubusercontent.com (this environment may
# push to the repository but not make GitHub "releases").
#
#     tools/pack/publish-release.sh VERSION SETUP_EXE KEY_FILE NOTES_FILE
#
#   VERSION     x.y.z: must be the version built into SETUP_EXE (checked:
#               a feed that names a newer version than the program it
#               points to would offer the same update forever)
#   SETUP_EXE   SKANPro-Setup.exe of a Windows build (branch dist-windows)
#   KEY_FILE    the update signing key; it never goes into a repository
#   NOTES_FILE  what is new, Markdown, Vietnamese
#
# In one commit: releases/VERSION/SKANPro-Setup.exe and NOTES.md, the
# signed latest.json at the top (what SKANPro reads), and the README's
# download link. GitHub's file server keeps an answer up to 5 minutes, so
# SKANPro sees the release within that, at its next hourly look.
#
# Once SKANPro has users other than the owner, publish only with his
# go-ahead (D-078).
set -euo pipefail

REPO=skan4life/skanpro-releases
RAW=https://raw.githubusercontent.com/$REPO/main
[ $# -eq 4 ] || { sed -n '2,23p' "$0"; exit 2; }
version=$1
# Whole paths: the work happens in a clone elsewhere.
setup=$(realpath "$2") key=$(realpath "$3") notes=$(realpath "$4")
here=$(cd "$(dirname "$0")" && pwd)

[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "not a version: $version" >&2; exit 2; }
built=$(python3 -I - "$setup" <<'PY'
import re, sys
data = open(sys.argv[1], "rb").read()
found = re.search(rb'name="SKANPro" version="(\d+\.\d+\.\d+)\.0"', data)
print(found.group(1).decode() if found else "")
PY
)
[ "$built" = "$version" ] || { echo "the program in $setup is version '${built:-unknown}', not $version" >&2; exit 1; }
[ -f "$notes" ] || { echo "no notes: $notes" >&2; exit 2; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
git clone -q --depth 1 "https://github.com/$REPO" "$work/repo"
cd "$work/repo"
if [ -e "releases/$version" ]; then
    echo "$version is already published" >&2
    exit 1
fi
mkdir -p "releases/$version"
cp "$setup" "releases/$version/SKANPro-Setup.exe"
cp "$notes" "releases/$version/NOTES.md"
python3 -I "$here/sign-feed.py" --key "$key" --version "$version" --release "releases/$version/SKANPro-Setup.exe" \
    --url "$RAW/releases/$version/SKANPro-Setup.exe" --os windows --out latest.json
size=$(stat -c %s "releases/$version/SKANPro-Setup.exe")
mb=$(python3 -I -c "import sys; print(f'{int(sys.argv[1]) / 1048576:.1f}'.replace('.', ','))" "$size")
cat > README.md <<EOF
# SKANPro: bản cài và bản cập nhật

**Tải SKANPro cho Windows 11:** [SKANPro-Setup.exe](https://github.com/$REPO/raw/main/releases/$version/SKANPro-Setup.exe)
(phiên bản $version, $mb MB, [có gì mới](releases/$version/NOTES.md)).

Mở tệp, chọn ổ đĩa hoặc thư mục, bấm **Cài đặt**. Windows có thể báo
"Windows đã bảo vệ máy tính của bạn" vì tệp chưa có chữ ký của nhà phát
hành: bấm **Thông tin thêm**, rồi **Vẫn chạy**.

Kho này chỉ chứa tệp cài và tệp cập nhật của trình duyệt SKANPro; mã nguồn
nằm ở một kho riêng. SKANPro tự hỏi ở đây mỗi giờ xem có bản mới không (tệp
\`latest.json\`, có chữ ký số của SKANPro). Khi có, nút **Cập nhật** hiện
trên thanh trên cùng của trình duyệt; bấm vào là nó tự tải, kiểm chữ ký, tự
cài rồi mở lại đủ các thẻ.

This repository holds only the installers and update packages of the
SKANPro browser (\`releases/<version>/\`). \`latest.json\` names the newest
one and is signed with SKANPro's update key (Ed25519); the browser checks
the signature, the size and the SHA-256 before it installs anything.
EOF
git add -A
git -c user.name=Claude -c user.email=noreply@anthropic.com commit -q -m "SKANPro $version" \
    -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
for attempt in 1 2 3 4; do
    git push -q origin HEAD:main && break
    [ "$attempt" = 4 ] && exit 1
    sleep $((attempt * 3))
done
echo "pushed $(git rev-parse --short HEAD): releases/$version ($size bytes) and latest.json"

# What the world now gets (the file server may still hand out an older
# latest.json for up to 5 minutes).
got=$(curl -sS -o "$work/setup.check" -w "%{http_code}" "$RAW/releases/$version/SKANPro-Setup.exe" || true)
if [ "$got" = 200 ] && cmp -s "$work/setup.check" "$setup"; then
    echo "served: $RAW/releases/$version/SKANPro-Setup.exe"
else
    echo "not served yet ($got): $RAW/releases/$version/SKANPro-Setup.exe" >&2
fi
