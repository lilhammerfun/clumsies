# Clumsies

> [!WARNING]
> **Do not use this version.** The 0.21 rewrite is experimental. Do not install it, connect your everyday agents, import real conversations, or open an existing library with it.
>
> Keep a separate backup of your existing data. There is no automatic migration from team libraries to personal memory. See the [0.20.9 documentation snapshot](https://github.com/lilhammerfun/clumsies/tree/v0.20.9/docs) for the previous design.

[简体中文](README.zh-CN.md) · [User guide](docs/index.md) · [Account and sync](docs/server.md) · [MIT license](LICENSE)

## What changed in 0.21

Clumsies 0.20 helped teams review and publish shared Markdown guidelines. Many useful details live only in conversation. Switch sessions or agents and you have to explain them again.

That is why 0.21 focuses on personal memory for AI agents. We removed the team library, draft reviews and publishing workflow from the main branch. Each account now has a personal graph of facts, preferences and instructions drawn from authorized conversations, with sources, project scope and validity dates.

Suppose you say “Project B uses SQLite for tests” while working in Project A. When an agent answers a question about tests in B, it can retrieve that fact. Follow the graph back to the original message in A to see whether the qualifier “for tests” survived, then correct or revoke the memory if needed.

Clumsies is free and open source under the MIT license. Memory extraction can use a local model or an external provider. External providers may receive conversation content and charge for usage.

[Memory graph](docs/public/space.png) · [Cross-project recall](docs/guides/projects.md) · [Retention and forgetting](docs/technical/retention.md)

## Isolated development tests only

Use a separate test environment, a disposable account and synthetic data for the steps below.

Install [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/), rustup, Bun 1.3.5 and Docker with Compose v2. The repository [pins the Rust toolchain](rust-toolchain.toml). Use MSVC on Windows. Windows runtime dependencies include WebView2 and the [Visual C++ x64 runtime](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist) for [ONNX Runtime](https://onnxruntime.ai/docs/install/). Linux needs libstdc++ with `CXXABI_1.3.15` for the bundled inference runtime. Debian 13 works.

Run these commands from the repository root.

```sh
bun install --frozen-lockfile
bun run dev:server
```

The terminal shows server logs. By default, development PostgreSQL (55432) and the cloud API (8080) listen on loopback. If `DATABASE_URL` is set, the server uses that database directly. Review [.env.example](.env.example) before changing the defaults.

In another terminal at the same root, check for `"status":"ok"` and start the desktop app.

```sh
curl -fsS http://127.0.0.1:8080/health
bun run dev
```

1. Enter a test address and choose **发送验证码**. When using the default development database without Resend, open the **Local development inbox** link printed in the API terminal and enter the six-digit code. Release builds use the hosted service. Debug builds use loopback and a separate `Personal Dev` directory for the daemon, credentials and local libraries.
2. In **设置记忆空间**, choose Codex or Claude Code. Review the configuration file before granting access. If the host prompts for approval, verify the path to the local `clumsies hook` command.
3. Select **连接模型**, choose a provider and test extraction with a fictional example. Choose **仅处理新消息** for new messages only, or explicitly include existing conversations. Manage the connection under **设置 → 语言模型**. See [Connect an agent](docs/guides/agent-runtime.md).
4. State an explicit preference. Search for the preference in the top bar, check where it applies and expand its source to read your original message. Change the maximum recall time under **检索与保留**.

The [first memory tutorial](docs/quickstart/index.md) also works without editing any host configuration. Connecting a host changes its local settings. The daemon can continue after the window closes. Knowledge and summaries sync by default and may contain excerpts. Original transcripts stay local by default. Read [retention and privacy](docs/guides/memory.md) before importing sensitive material.

## Review the desktop UI in a browser

With dependencies installed and Docker running, run `bun run preview:desktop` from the repository root. The script uses Python 3, Rust and Node.js (20.19 or later in the 20.x series, or 22.12+). The command starts its own services.

To inspect setup with a sample conversation and Codex already connected, run `bun run preview:desktop --setup --port 1422` and open the [setup preview](http://127.0.0.1:1422/). Key entry and model testing are available only in the desktop app.

Open the [local preview](http://127.0.0.1:1421/), search for Clumsies and select the project. In the details panel, click HawDB to open that node. To see how the two are connected, expand **数据库** (Database) and click the memory to inspect its source.

Press Ctrl+C to stop the preview and discard its temporary account and sample library. The graph uses SVG so reviewers can annotate individual elements. [Use the desktop Canvas renderer](http://127.0.0.1:1421/?renderer=canvas) to compare rendering. Test sign-in, sync, host connections and file imports in the desktop app.

## Verify and package

```sh
bun run check && bun run test && bun run build
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace -- --test-threads=1
bun run verify:memory
python3 dev/verify-personal.py
bun run build:docs && bun dev/check-docs-search.mjs && python3 dev/check-doc-assets.py
```

Run the Rust suite serially to avoid competing for the same CPU and disk during the 40 ms initial retrieval window.

`bun run verify:memory` uses an optimized build to process the [same synthetic conversations](crates/clumsiesd/src/personal/tests/quality.json) through live ingestion and historical import in separate local libraries. It reports sample counts and failing examples for identity, relationships, sources, corrections and follow-up retrieval. It requires no account, Docker or model credentials.

Follow the [service settings](docs/guides/agent-runtime.md) to set the SystemOne URL, model and credentials. Set `CLUMSIES_SYSTEMONE_MODE=background` for a [self-hosted CPU service](deploy/systemone/README.md). These tests send only synthetic examples and leave personal libraries untouched. Provider charges may apply.

- `bun run verify:systemone` checks eight replies and reports response times, misclassifications, missed and unnecessary searches, and surprise scores.
- `bun run verify:systemone:full` adds three sets totaling 116 replies and 16 cases involving ambiguous names. In background mode it also checks storage and replay.
- `bun run verify:personal --release --systemone` uses a disposable account and two synthetic exchanges. It checks consent, immediate expansion, late recognition of an omission, stable replay and revocation. It requires Docker and background mode.

`python3 dev/verify-personal.py` uses temporary profiles and disposable PostgreSQL. It exercises sign-in, project recognition in prompt hooks, splitting and merging namesakes, historical queries, feedback, synchronization, release of originals and account isolation. Use `--oidc` to test browser login with an isolated identity provider. Pass `--offline` for signed-out startup, restart and MCP checks only.

Run `python3 dev/verify-personal.py --measure-recall` to add a temporary account with 124 statements. It repeats four queries 30 times each to check a direct fact, a two-hop path, a local instruction and an example from another project. Expect 30/30 for each. An instruction from the wrong project fails the check. The 95th percentile for search covers local retrieval. The CLI result also includes process startup and local communication. Both vary with load and hardware.

[Fact extraction](crates/clumsiesd/src/personal/analysis/extractor.rs) uses the entity and relationship templates from Chronicle Core. [Interval resolution](crates/clumsiesd/src/personal/world/temporal.rs) uses its temporal rules. Clumsies checks project applicability, evidence and conflicts locally and stores the graph in HawDB.

The optional Chinese extraction test requires a local Chat Completions server with JSON output. Substitute its port and model name below. The test sends synthetic material only. The project founder should appear as a candidate after one observation. A second independent experience should activate the same relationship and make it retrievable from another project.

```sh
CLUMSIES_EXTRACTOR_URL=http://127.0.0.1:8081/v1/chat/completions \
CLUMSIES_EXTRACTOR_MODEL=Qwen3-4B-Instruct-2507-4bit \
cargo test --locked -p clumsiesd --lib local_chinese_relation_extraction -- --ignored --nocapture
```

Build on each OS with `bun run bundle --bundles app` (macOS), `bun run bundle --bundles nsis` (Windows) or `bun run bundle --bundles deb` (Linux). Local macOS builds default to ad hoc signing. Distribution requires separate signing and notarization.

| Area | Entry points |
| --- | --- |
| Desktop and agent integration | [Tauri + React](apps/desktop), [CLI and MCP](crates/cli), [local protocol](crates/bridge) |
| Project identity and factual relationships | [Project examples](docs/guides/projects.md), [claims and entities](crates/memory/src/world.rs), [local interpretation](crates/clumsiesd/src/personal/world) |
| Formation, feedback, recall and retention | [Domain rules](crates/memory), [resident service and HawDB](crates/clumsiesd/src/personal) |
| Accounts and sync | [Axum and PostgreSQL](crates/server), [troubleshooting](docs/performance/observability-runbook.md) |
| Verification and delivery | [Acceptance script](dev/verify-personal.py), [CI](.github/workflows/ci.yml), [packaging](.github/workflows/release.yml) |

After closing the window, run `target/debug/clumsies stop` to stop the daemon. Press Ctrl+C in the server terminal and run `bun run dev:infra:down` to stop the development database while keeping its volume.
