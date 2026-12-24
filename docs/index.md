# Introduction

> [!WARNING]
> **Do not use this version.** The 0.21 rewrite is experimental. Do not install it, connect your everyday agents, import real conversations, or open an existing library with it.

Starting with 0.21, Clumsies is moving from a shared Markdown library for teams to personal memory for AI agents. The organization, draft, review and publishing workflow from 0.20 has left the main branch. Each account now has a personal graph of facts, preferences and instructions drawn from authorized conversations, with sources, project scope and validity dates.

Keep a separate backup of your existing data. There is no automatic migration from team libraries to personal memory. See the [0.20.9 documentation snapshot](https://github.com/lilhammerfun/clumsies/tree/v0.20.9/docs) for the previous design.

Clumsies is free and open source under the MIT license. Memory extraction can use a local model or an external provider. External providers may receive conversation content and charge for usage.

## Find a memory in the graph

Press `⌘ K` or `Ctrl K` and enter a name, alias or phrase. Select a result with the arrow keys and press Enter to locate it. Search covers memories beyond the current view. The desktop interface is in Chinese.

[![Objects and relationships in the memory graph](/space.png)](/space.png)

Take the example “Glimpse uses Tauri.”

- **Select Tauri** to see its connections. Follow the lines to find other projects that use it.
- **Select the line labeled 使用 (uses)** to inspect the relationship. Expand the source in the right panel to check the original wording. Select **打开对话** to read the surrounding conversation.
- **Drag a node** to reposition it, drag the canvas to pan, or scroll to zoom. Lines represent relationships. Two nodes can sit close together without sharing a connection.

## Check an answer

The graph shows what the agent understood. If you said “We use SQLite only for testing” and the memory omits “only for testing,” [correct the memory](./guides/memory). The original message stays intact.

If the memory looks right, open **筛选记忆 → 对话** (Filter → Conversations), select the question and expand **检索记录** (recall history). Check what Clumsies supplied, then compare it with the answer and any usage report to see what the agent used.

## Manage your library

- [Sync memories to another computer](./server)
- [Limit when an instruction applies](./guides/projects)
- [Keep a summary, delete a transcript or revoke an instruction](./guides/memory)
- [Understand how feedback affects recall](./architecture)
- [Troubleshoot missing memories and sync issues](./performance/observability-runbook)

## Engineering

[System architecture](./technical/) traces a prompt through the local service. To audit an assertion, start with [facts, sources and versions](./technical/graph). To investigate a missed result, inspect the [retrieval stages and time budget](./technical/retrieval), then check the [regression cases](./technical/evaluation).
