#!/usr/bin/env bash
# From the repository root: deploy/site.sh SSH_TARGET
# Use deploy/downloads/publish.sh first when adding a new desktop release.
# /srv/www also hosts unrelated sites. Never mirror the root or replace Caddy.
set -euo pipefail
target=${1:?Specify the production SSH target}
[[ $target != -* ]]
version=$(python3 -c 'import json; print(json.load(open("apps/desktop/src-tauri/tauri.conf.json"))["version"])')
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
manifest="deploy/downloads/$version.sha256"
previous=${CLUMSIES_PREVIOUS_INDEX_SHA256:-}
[[ -z $previous || $previous =~ ^[a-f0-9]{64}$ ]]
export CLUMSIES_DOCS_BASE=/personal/
python3 dev/check-doc-assets.py
bun dev/check-site.mjs
bun run build:docs
bun dev/check-docs-search.mjs
test -s "$manifest"

ssh_opts=(-o BatchMode=yes -o StrictHostKeyChecking=yes -o ClearAllForwardings=yes -o SessionType=default)
stage=$(ssh "${ssh_opts[@]}" "$target" 'mktemp -d /srv/.clumsies-site-XXXXXXXX')
[[ $stage =~ ^/srv/\.clumsies-site-[A-Za-z0-9]{8}$ ]]
cleanup() {
  # shellcheck disable=SC2029
  ssh "${ssh_opts[@]}" "$target" "rm -rf -- '$stage'" || true
}
trap cleanup EXIT
rsync -rt --exclude='.*' -e "ssh ${ssh_opts[*]}" site/index.html site/assets docs/.vitepress/dist "$manifest" "$target:$stage/"

# shellcheck disable=SC2029
ssh "${ssh_opts[@]}" "$target" "bash -se -- '$stage' '$version' '$previous'" <<'REMOTE'
set -euo pipefail
stage=$1
version=$2
previous=$3
release="/srv/www/downloads/$version"
exec 9>/srv/.clumsies-publish.lock
flock 9
cd "$stage"
for dir in /srv/www /srv/docs /srv/www/assets /srv/docs/personal /srv/www/downloads "$release"; do
  test ! -L "$dir"
done
test -s index.html && test -s dist/index.html && test -s dist/zh/quickstart/index.html || exit 1
if [[ -n $previous ]]; then
  echo "$previous  /srv/www/index.html" | sha256sum --check --strict
fi
cmp "$version.sha256" "$release/SHA256SUMS"
(cd "$release" && sha256sum --check --strict SHA256SUMS)
revision=$(find assets -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum | sha256sum | cut -c1-12)
web="assets/web-$revision"
test ! -L "/srv/www/$web"
sed -i "s|/assets/|/$web/|g" index.html
backup=$(mktemp -d /srv/.clumsies-backup-XXXXXXXX)
echo "Previous files: $backup"
if [[ -f /srv/www/index.html ]]; then cp -p /srv/www/index.html "$backup/index.html"; fi

# Open tabs keep loading assets by their original content revision.
if [[ -d /srv/www/$web ]]; then
  diff -qr assets "/srv/www/$web"
else
  chmod -R u=rwX,go=rX assets
  mv -T assets "/srv/www/$web"
fi
restore() {
  if [[ -d "$backup/docs" ]]; then rsync -rcp "$backup/docs/" /srv/docs/personal/; fi
  if [[ -f "$backup/index.html" ]]; then
    cp -p "$backup/index.html" restore.html
    mv -Tf restore.html /srv/www/index.html
  fi
}
trap restore EXIT
sync=(rsync -rcp --delay-updates --chmod=D755,F644 --backup)
"${sync[@]}" --backup-dir="$backup/docs" dist/ /srv/docs/personal/
verify() {
  local expected=$1 host=$2 path=$3
  curl --fail --silent --show-error --max-time 20 --resolve "$host:443:127.0.0.1" "https://$host$path" | cmp - "$expected"
}
verify dist/zh/quickstart/index.html docs.clumsies.ai /personal/zh/quickstart/
verify dist/server.html docs.clumsies.ai /personal/server
verify dist/zh/technical/identity.html docs.clumsies.ai /personal/zh/technical/identity
while IFS= read -r -d '' asset; do
  verify "$asset" clumsies.ai "${asset#/srv/www}"
done < <(find "/srv/www/$web" -type f -print0)
verify "$version.sha256" clumsies.ai "/downloads/$version/SHA256SUMS"
chmod 644 index.html
cp index.html expected.html
mv -Tf index.html /srv/www/index.html
verify expected.html clumsies.ai /
trap - EXIT
echo "Homepage, assets, docs and downloads verified for $version."
REMOTE
