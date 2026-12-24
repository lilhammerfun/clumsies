# Introduction

Connect Codex or Claude Code to let Clumsies extract facts and preferences from conversations you share. Your agent can retrieve them in a new conversation. You can check their sources in your personal knowledge graph.

<div class="pico">
  <a class="start" href="./quickstart/">Install and sign in</a>
  <a href="./guides/agent-runtime">Connect an agent</a>
</div>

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
