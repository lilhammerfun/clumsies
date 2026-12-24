# CPU decision service for Clumsies

This service answers the [System One](https://docs.system-one.dev/en/docs/api) Choice and Score requests used by Clumsies. It runs [Ollaya 0.18.0](https://github.com/ollaya-dev/ollaya/blob/v0.18.0/docs/api.md) with [Winnow E4B Q8_0](https://ollaya.dev/library/winnow) on a Linux x86-64 host. The [Compose project](compose.yaml) caps the container at six CPUs and 16 GiB RAM. It requests no GPU, publishes no host port and mounts only the selected model files, read-only.

The app sends short excerpts to this host when the owner grants external analysis. Use a separate private key for the decision service. Do not distribute it with desktop builds, agent configuration, the web site or the Caddyfile.

## Install the model and service

Use a private server directory such as `/opt/clumsies-systemone`. Copy `compose.yaml` and `prepare.py` there. Run the following from that directory as the administrator. The existing gateway must be attached to the Docker network `clumsies_clumsies`. Allow 17 GB of free disk during preparation for the download and verified copy.

```sh
set -eu
umask 077
docker network inspect clumsies_clumsies >/dev/null
test ! -e .env
test ! -e library
printf 'OLLAYA_API_KEY=%s\n' "$(openssl rand -hex 32)" >.env
docker compose config --quiet
image=$(docker compose config --images)
docker pull "$image"
install -d -m 0750 -o 65532 -g 65532 models
(
  staging=$(docker run --rm --detach --user 65532:65532 -e HOME=/tmp \
    -e OLLAYA_MODELS=/models -e OLLAYA_HOST=127.0.0.1:11435 -e OLLAYA_DEVICE=cpu \
    -v "$PWD/models:/models" "$image" serve)
  trap 'docker stop "$staging" >/dev/null' EXIT
  docker exec "$staging" /usr/bin/ollaya pull winnow:e4b
)
python3 prepare.py models
docker compose up -d --wait --wait-timeout 95
docker compose exec -T decisions /usr/bin/ollaya ps
```

[Preparation](prepare.py) checks the pinned manifest and every copied layer by SHA-256 before publishing `library/`. A different manifest stops installation. Review the new artifacts and repeat the quality evaluation before changing a pin. Once the service is healthy, the staging directory `models/` is unnecessary. The service uses `library/` exclusively.

Expect one resident model named `winnow:e4b`, device `cpu`, ID prefix `dd4bf88aa50b`. When the process has no resident model the health check runs a fixed synthetic question to warm it. Subsequent checks only inspect residency. A warm model can still take several seconds to respond.

## Connect the gateway

In the existing `app.clumsies.ai` site, insert the `@systemone` matcher, request size limit and corresponding proxy block from the [gateway configuration](../Caddyfile) before the existing upstreams. Preserve site-specific routes and the filtered access log. This exposes only `POST /v1/systemone`. Do not forward the model management APIs. Leave the host ports unpublished.

Back up the active file first. For a single-file bind mount preserve the file inode when installing changes. Check that the host and container see the same bytes. Validate before the graceful reload. If verification fails, restore the backup and reload.

```sh
docker exec clumsies-caddy-1 caddy validate --config /etc/caddy/Caddyfile --adapter caddyfile
docker exec clumsies-caddy-1 caddy reload --config /etc/caddy/Caddyfile --adapter caddyfile
curl -fsS https://app.clumsies.ai/health
curl -sS -o /dev/null -w '%{http_code}\n' -H 'Content-Type: application/json' \
  -d '{}' https://app.clumsies.ai/v1/systemone
```

The account service must still return `status=ok`. The anonymous POST must return 401. A successful authorized evaluation is required before accepting the deployment.

## Verify a client

In a client shell, provide the server's `OLLAYA_API_KEY` as `CLUMSIES_SYSTEMONE_API_KEY` using private secret storage. Use the same server address and model that will receive the owner's grant. From the Clumsies repository root run

```sh
export CLUMSIES_SYSTEMONE_URL=https://app.clumsies.ai/v1/systemone
export CLUMSIES_SYSTEMONE_MODEL=winnow:e4b
export CLUMSIES_SYSTEMONE_MODE=background
bun run verify:systemone:full
bun run verify:personal --systemone
```

The full suite sends 124 synthetic feedback requests and 16 name disambiguation requests. In background mode it sends one additional request to verify storage and replay in a temporary HawDB library. Allow about 17 minutes on this CPU configuration. The personal check sends two synthetic exchanges from a disposable account using PostgreSQL in Docker and a real daemon. It verifies immediate and delayed recognition of omissions, stable replay and revocation. Neither test enables analysis in a personal account. See [agent settings](../../docs/guides/agent-runtime.md) for the separate grant.

## Operate and recover

On the client, `clumsies --json status` should show the intended origin under `system_one` and `background` under `system_one_mode`. A missing mode can indicate an older daemon. After closing the app, run `clumsies stop` and relaunch with the correct environment.

From the server directory, inspect status, model residency and errors without printing the environment.

```sh
docker compose ps
docker compose exec -T decisions /usr/bin/ollaya ps
docker compose logs --tail 40 decisions
```

A 401 with a configured client indicates a missing or mismatched key. Check the process that started the daemon. For a 502 or 503 check container health, model residency, gateway network membership and queue pressure. To rotate the key, replace the private `.env` with a file of mode 0600, recreate the service with `docker compose up -d --force-recreate --wait`, update the client secret and restart the daemon. Avoid logging fully expanded Compose configuration.

To retire the service, disable external analysis on clients, remove only the decision route, validate and reload Caddy, then run `docker compose down` here. This project owns no account storage. The external gateway network remains intact.
