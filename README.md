# Clumsies

English · [简体中文](README.zh-CN.md) · [Documentation](docs/index.md) · [Website](https://clumsies.ai/)

Clumsies is a free, open-source personal memory system for Codex and Claude Code. It turns conversations you authorize into a graph of facts, preferences and instructions that agents can recall across sessions.

> [!WARNING]
> **Do not use the 0.21 preview.** The rewrite is experimental. Do not install it, connect your everyday agents, import real conversations or open existing data with it.
>
> Keep a separate backup of your 0.20 data. There is no automatic migration from a team library to a personal library.

## Why the project changed direction

[Clumsies 0.20](https://github.com/lilhammerfun/clumsies/tree/v0.20.9) helped teams review and publish Markdown guidelines. Many decisions and preferences never make it into a shared document. You explain them once in a conversation, then have to repeat them when you switch agents or projects.

Starting with 0.21, each account has a personal memory graph. The team library, draft review and publishing workflow are no longer part of the application. You control which conversations contribute to memory and can inspect what an agent received.

## How a memory works

While working in Orion, you tell Codex that **Dawn uses SQLite for tests**. Later, you open Dawn in Claude Code and ask how to set up the test database.

- **Recall by project.** Clumsies can retrieve the fact about Dawn even though you mentioned it in Orion. Orion’s instructions for formatting answers stay scoped to Orion.
- **Check the evidence.** Follow the database relationship in the graph to the original message. If the agent treated SQLite as the production database, check whether the memory lost the qualifier “for tests.”
- **Correct a mistake.** Edit the memory or revoke it. Version history preserves the earlier wording. The recall history for a conversation shows which version Clumsies supplied at the time.

![Personal memory graph showing entities and their relationships](docs/public/space.png)

[Project scope](docs/guides/projects.md) · [Corrections and deletion](docs/guides/memory.md) · [Retention and forgetting](docs/technical/retention.md)

## Data and model costs

The desktop service retrieves memories locally. When sync is enabled, memories, summaries and source information can leave the device. Full transcripts stay local by default, but summaries may contain excerpts.

Extracting entities and relationships requires a connected model. You can run one locally. External providers may receive conversation content and charge for usage. See [agent and model settings](docs/guides/agent-runtime.md) and [account sync](docs/server.md).

## Quick start for contributors

Use an isolated development environment and synthetic data only. With rustup and a native linker installed, run the following from the repository root. The [toolchain file](rust-toolchain.toml) selects Rust 1.98.0.

```sh
cargo test --locked -p clumsies-memory --lib
```

These tests run without an account, Docker or model credentials. Look for `test result: ok`. One test checks that a quoted or temporary request does not become a standing instruction.

### Desktop development

Install the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/), Bun 1.3.5 and Docker with Compose v2. Start Docker and leave `DATABASE_URL` unset so the development server starts its own PostgreSQL instance. See [optional settings](.env.example).

```sh
bun install --frozen-lockfile
bun run dev:server
```

In a second terminal at the repository root, check that the API reports `"status":"ok"` before starting the desktop app.

```sh
curl -fsS http://127.0.0.1:8080/health
bun run dev
```

The desktop interface is in Chinese. With the default database and no Resend configuration, use the **Local development inbox** link in the server terminal to retrieve a test sign-in code. The [first memory exercise](docs/quickstart/index.md) includes a demo host that leaves your agent configuration untouched.

## Development and verification

| Area | Source |
| --- | --- |
| Desktop and agent connections | [Tauri and React](apps/desktop) · [CLI and MCP](crates/cli) · [Host integration](crates/bridge) |
| Memory formation and recall | [Domain rules](crates/memory) · [Local service and HawDB](crates/clumsiesd/src/personal) |
| Accounts and sync | [Axum and PostgreSQL](crates/server) |

Run the desktop checks from the repository root. The final command compares live ingestion and historical import using the same [synthetic conversations](crates/clumsiesd/src/personal/tests/quality.json).

```sh
bun run check
bun run test
bun run build
bun run verify:memory
```

See [memory evaluation](docs/technical/evaluation.md) and [CI](.github/workflows/ci.yml) for the full checks. When [reporting a problem](https://github.com/lilhammerfun/clumsies/issues), use a fictional example and omit credentials and private conversations.

## License

[MIT](LICENSE)
