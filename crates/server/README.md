# Personal account and synchronization service

`clumsies-server` is the Axum service for personal accounts. It uses PostgreSQL 16. The client keeps its own HawDB and performs recall locally. A request cannot use a supplied account identifier to select another library.

## Start from the repository root

```sh
bun run dev:server
```

By default the development script starts a dedicated PostgreSQL instance, binds the API to loopback and prints a temporary local inbox URL. Send to a test address, then refresh that page to read the latest code. It only starts a capture inbox with the default development database and no mail credentials. An explicit `DATABASE_URL` uses that database and requires configured authentication. Keep development databases separate from live accounts.

## Hosted service credentials

Supply these settings to the API process only. The packaged client uses `https://app.clumsies.ai`. Credentials belong to Clumsies and must never be bundled in the app or the website.

| Method | Server settings | Provider configuration |
| --- | --- | --- |
| Email | `RESEND_API_KEY`, `CLUMSIES_EMAIL_FROM`, `CLUMSIES_EMAIL_CODE_SECRET` | Use a sender on a verified Resend domain. Generate a separate signing secret with `openssl rand -hex 32` and share it across replicas |
| Google | `CLUMSIES_GOOGLE_CLIENT_ID`, `CLUMSIES_GOOGLE_CLIENT_SECRET` | Web application redirect URI `https://app.clumsies.ai/api/auth/google/callback` |
| GitHub | `CLUMSIES_GITHUB_CLIENT_ID`, `CLUMSIES_GITHUB_CLIENT_SECRET` | OAuth App callback `https://app.clumsies.ai/api/auth/github/callback` |

Callbacks use `CLUMSIES_PUBLIC_ORIGIN`. Register separate development clients for loopback callbacks. An incomplete method prevents startup. Omit an entire group to disable a method. At least one method is required. Before releasing, check all three capabilities and complete a sign-in for each channel.

```sh
curl -i http://127.0.0.1:8080/health
curl -fsS http://127.0.0.1:8080/v1/session/methods
docker compose ps
```

Readiness checks connectivity to PostgreSQL. A healthy service returns 200, a version and a request ID. The service logs go to the invoking terminal or `docker compose logs --tail 80 server`. Keep `/metrics` private.

## Check the hosted personal API

Use the public endpoints to verify routing after a release. Both responses should be HTTP 200. Check the version in the first response and look for `true` under `email`, `google` and `github` in the second.

```sh
curl -fsS https://app.clumsies.ai/health
curl -fsS https://app.clumsies.ai/v1/session/methods
```

The shared gateway routes the personal session endpoints, sync, health and the two provider callbacks to `personal-api:8080`. The earlier service retains its other paths, including `/api/v1/admin/health` and `/login/oauth2/code/oidc`. Preserve these routes when changing the shared gateway. Keep the personal database on its own network and volume. A backup of the earlier database does not include personal libraries.

Run the following on the API host. The personal service and its credentials live under `/opt/clumsies-personal`. Check that both containers are healthy. Review logs by request ID without recording codes, access tokens or callback query strings.

```sh
cd /opt/clumsies-personal
docker compose ps
docker compose logs --tail 80 personal-api
```

Send login mail from `Clumsies <login@auth.clumsies.ai>` using a Resend key restricted to sending from `auth.clumsies.ai`. Keep the signing secret independent of the delivery key. To test delivery without creating an account, request a code for `delivered@resend.dev` and check the delivery event in Resend. Only verification creates an account.

## HTTP contract

| Method and route | Purpose |
| --- | --- |
| `GET /v1/session/methods` | Report availability of email, Google and GitHub |
| `POST /v1/session/email/send` | Send a six-digit code and return a challenge ID and resend delay |
| `POST /v1/session/email/verify` | Exchange the ID and code for a session. Create the library on first use |
| `POST /v1/session/browser` | Start Google or GitHub authorization for the daemon's loopback port |
| `GET /api/auth/{provider}/callback` | Claim state for the selected provider and return a single-use receipt to loopback |
| `POST /v1/session/redeem` | Exchange the daemon's secret proof and the browser receipt for a session |
| `POST /v1/session/logout` | Revoke the bearer session |
| `POST /v1/sync` | Exchange a device's authorized changes and acknowledge its cursor |
| `GET /health`, `GET /metrics` | Database readiness and operational metrics |

The daemon keeps the session token. The service stores its digest and a 30-day expiration. The [wire types](../memory/src/sync.rs) define each exchange, including the device ID, cursor, original-content policy and up to 40 changes. The body limit is 4 MiB and each serialized document is limited to 1 MiB. A single owner transaction checks expected versions, writes accepted changes and returns acknowledgments, conflicts and deltas. A cursor acknowledges data already committed at the device.

The service initializes a separate `personal` schema. A verified issuer and subject retain their previous binding. An email-code account is keyed separately by normalized address. Signing in never merges independent identities. Username-only accounts can no longer sign in after logout or expiry. Preserve the underlying records and plan verified recovery before upgrading any service with such accounts. Earlier content and memberships are outside the new library. Back up the database and verify credential behavior against a copy before changing an existing deployment.

## Test with disposable data

```sh
cargo test --locked -p server -- --include-ignored --test-threads=1
cargo test --locked -p clumsiesd --lib personal::tests::cloud -- --ignored --test-threads=1
python3 dev/verify-personal.py --oidc
```

These tests require Docker. When using a non-default Unix socket, export `DOCKER_HOST="$(docker context inspect --format '{{.Endpoints.docker.Host}}')"` for the Rust test containers. The acceptance script creates its own local database, server, host files and device directories.
