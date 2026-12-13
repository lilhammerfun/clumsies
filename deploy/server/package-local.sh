#!/usr/bin/env bash
# Build and validate local Linux API images. Only the desktop app is distributed.
set -euo pipefail
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\([0-9.]*\)"$/\1/p' crates/server/Cargo.toml)
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for arch in arm64 amd64; do
  tag="clumsies/personal-server:$version-$arch"
  BUILDX_GIT_INFO=false docker buildx build --load --provenance=false --platform "linux/$arch" \
    -t "$tag" -f crates/server/Dockerfile .
  [[ $(docker image inspect --format '{{.Architecture}}' "$tag") == "$arch" ]]
  sed -e "s/__VERSION__/$version/g" -e "s/__ARCH__/$arch/g" \
    deploy/server/compose.local.yaml > "$work/compose.yaml"
  docker compose -f "$work/compose.yaml" config --quiet
  echo "Validated $tag"
done
