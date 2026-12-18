#!/usr/bin/env bash
# Publish one immutable set before the homepage advertises it.
# Usage from repo root: deploy/downloads/publish.sh SSH_TARGET output
set -euo pipefail
target=${1:?Specify the production SSH target}
packages=${2:?Specify the directory containing the built packages}
version=$(python3 -c 'import json; print(json.load(open("apps/desktop/src-tauri/tauri.conf.json"))["version"])')
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && $target != -* ]]
manifest="$PWD/deploy/downloads/$version.sha256"
files=()
while read -r digest name extra; do
  [[ $digest =~ ^[a-f0-9]{64}$ && $name =~ ^Clumsies_[A-Za-z0-9_.-]+$ && $name == "Clumsies_${version}_"* && -z $extra ]]
  [[ "$name" != *_server_* ]] || { echo "Only desktop installers belong in public downloads" >&2; exit 1; }
  [[ -f "$packages/$name" && ! -L "$packages/$name" ]]
  files+=("$packages/$name")
done < "$manifest"
(( ${#files[@]} > 0 ))
(cd "$packages" && shasum -a 256 --check "$manifest")
ssh_opts=(-o BatchMode=yes -o StrictHostKeyChecking=yes -o ClearAllForwardings=yes -o SessionType=default)
stage=$(ssh "${ssh_opts[@]}" "$target" 'mktemp -d /srv/.clumsies-release-XXXXXXXX')
[[ $stage =~ ^/srv/\.clumsies-release-[A-Za-z0-9]{8}$ ]]
cleanup() {
  # shellcheck disable=SC2029
  ssh "${ssh_opts[@]}" "$target" "rm -rf -- '$stage'" || true
}
trap cleanup EXIT
rsync -rt -e "ssh ${ssh_opts[*]}" "${files[@]}" "$manifest" "$target:$stage/"
# shellcheck disable=SC2029
ssh "${ssh_opts[@]}" "$target" "bash -se -- '$stage' '$version'" <<'REMOTE'
set -euo pipefail
stage=$1
version=$2
root=/srv/www/downloads
test -d /srv/www && test ! -L /srv/www && test ! -L "$root" || exit 1
mkdir -p "$root"
cd "$stage"
mv "$version.sha256" SHA256SUMS
sha256sum --check --strict SHA256SUMS
exec 9>/srv/.clumsies-publish.lock
flock 9
if [[ -e "$root/$version" || -L "$root/$version" ]]; then
  test ! -L "$root/$version"
  cmp SHA256SUMS "$root/$version/SHA256SUMS"
  (cd "$root/$version" && sha256sum --check --strict SHA256SUMS)
  echo "Release $version already verified."
else
  chmod 644 ./*
  chmod 755 .
  mv -T "$stage" "$root/$version"
  echo "Published verified downloads at $root/$version"
fi
REMOTE
