# System architecture

> [!WARNING]
> Experimental build. Do not use. This page is for isolated tests with synthetic data only.

When an agent misses something you told it, work backward from its answer. Check what the host received, which assertions were valid at the time, and which conversation supported them. Clumsies stores different information at each step.

## Three views of memory

| View | Question | Representation |
| --- | --- | --- |
| Content | Which database does the agent think Glimpse uses? | Objects, relationships, properties and conditions in a personal knowledge graph |
| Evidence | Was the conversation about testing or production? | Authorized session events, retained passages and links to supporting or contrary observations |
| Mechanism | Why did SQLite come up? When did a correction take effect? | Formation and revision rules, retrieval records, strength and retention decisions |

The graph represents the agent’s understanding. It can be wrong. If the user said “Glimpse uses SQLite only in tests” and the graph lost the condition, inspect extraction. If the condition is intact but SQLite was offered for production, inspect retrieval. If the host received the right facts, check what the agent actually used.

### Version scope

The [0.21.3 CLI](../reference/cli) supports valid-time and record-time queries and [identity splits and merges](./identity). [Node strength](./retention#node-strength) is tracked separately from evidence for a relationship. [Evaluation tools](./evaluation) are available in the source tree. Integrations should read the values returned for each request.

## The path to an answer

In this example the host can record events and retrieve memories. The user rejects the last answer without resolving the original task. The agent invokes `clumsies hook` locally. Pink arrows mark the context sent to the agent and the expanded lookup.

[![Local calls from the first question through a rejection and a deeper lookup](/technical/turn-en.svg)](/technical/turn-en.svg)

`UserPromptSubmit` runs before the first model request of the turn. `clumsiesd` interprets feedback, identifies the goal, searches the local library and checks permissions and versions before returning. The host supplies `additionalContext` to the agent. Delivery alone says nothing about which entries influenced the answer.

The host sends `Stop` when an answer ends. A user saying “stop here” on the next turn issues a new instruction. The two events follow different [feedback rules](./ingestion#feedback).

## Background work

The local service commits observations, directly recognized assertions and pending work together. Three tasks can then progress independently.

- **Analysis** reads permitted passages and proposes inferences. When a response arrives, the service checks for revoked permissions, changed evidence and missing originals before accepting it.
- **Indexing** derives search data from committed records. The library checks stale candidates against current records, so revocation takes effect even if the vector index is behind.
- **Sync** exchanges permitted records using account and device progress. Whether a second device can quote a passage depends on retention and sync settings. Lookups run locally.

A new relationship can appear in the graph before semantic search finds it. Check [index progress](./storage) and then the [retrieval trace](./retrieval#trace).

## Technology and process boundaries

| Component | Technology | Responsibility |
| --- | --- | --- |
| Desktop | Tauri 2, React 19, TypeScript, Vite | One memory space across three operating systems. Tauri commands handle file selection, connections and local operations |
| Graph and UI | AntV G6, Dagre, TanStack Query and Virtual, Base UI | Drawing, layout, incremental reads and long lists. Position affects only the view |
| Host integration | Rust CLI, hooks, MCP over stdio | Normalize visible events, deliver context and accept usage reports |
| Local service | Rust, Tokio, `clumsiesd`, HawDB | Own the active library, transactions, relationship queries and retrieval deadlines |
| Analysis and search | Local rules, optional SystemOne, Chronicle prompt templates, FastEmbed | Recognize explicit statements, classify feedback, propose assertions and run semantic search locally. See [configuration](../guides/agent-runtime) |
| Personal service | Axum, SQLx, PostgreSQL | Accounts, devices, sync versions and change order |

The desktop, CLI and hooks share one local writer. On macOS and Linux the service checks the peer on a Unix domain socket. On Windows it restricts the named pipe to the current user’s SID. Hooks can run after the window closes. The service also checks the account, library, device and host permissions.

## Browsing and recall

Searching the desktop for SQLite returns objects and neighbors that the owner can inspect. Selecting a relationship exposes its conditions, sources and dates, including material needed for historical review. Supplying context to an agent also depends on the current task, applicable instructions, quoting permission and remaining time. The same graph supports both queries.

In the source tree, start at `apps/desktop/src-tauri/src/commands.rs` for desktop calls or `crates/cli/src/hook.rs` for host events. Both reach `crates/clumsiesd/src/personal` through `crates/bridge`. The rules for versions, feedback, time budgets and retention live in `crates/memory/src`. See [evaluation](./evaluation) for focused regression tests.
