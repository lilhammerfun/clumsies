# Connect an agent

Sign in and open **设置 → 接入与导入** on a device you control. Authorization belongs to one account on one device. Enable each host separately on another machine.

## Use live conversations

1. Choose **接入** beside Codex or Claude Code. Review the target file and select **允许接入**.
2. Open `/hooks` in Codex or check your Claude Code hooks. Inspect the paths for `SessionStart`, `UserPromptSubmit`, `PostToolUse` and `Stop`. Only trust the verified local `clumsies hook` commands when prompted. Start a new session. Some Codex versions also support `Interrupt`. Host trust and local authorization are separate steps.
3. State a preference for this project. Check the prompt under **筛选记忆 → 对话** (conversations). Ask a related question in another session in the same project and check **检索记录** (recall history) to see the offered memories.
4. Use **重连** and review the hooks again if you move the installation or an older connection lacks `SessionStart`. Choose **断开** to remove the integration. [Manage existing memories](./memory) separately.

| Host | Default file | Root override |
| --- | --- | --- |
| [Codex](https://developers.openai.com/codex/hooks/) | `~/.codex/hooks.json` | `CODEX_HOME` |
| [Claude Code](https://code.claude.com/docs/en/hooks) | `~/.claude/settings.json` | `CLAUDE_CONFIG_DIR` |

Clumsies preserves unrelated settings. With recall enabled, the host calls the local service through `UserPromptSubmit`. The service checks the account, permissions and applicability of each match. The host receives relevant memories in `additionalContext` before the first model request of the turn. This works without a plugin, a skill or an MCP server. The conversation can continue if the hook is unavailable.

With recording enabled, consecutive prompts in the same session can refer back to an unchanged preference by its revision. A `SessionStart` event on resume or compaction clears those references. The next matching prompt receives the text again. Previously supplied text can remain in the host's conversation history.

When recording is allowed, Clumsies saves tool status and the visible final answer if the host supplies them. Whether the agent used a memory requires separate evidence.

See [Memory across projects](./projects) for project identity and instruction scope.

## Import a file

Choose **设置 → 接入与导入 → 导入会话** and select one Codex or Claude Code JSONL transcript. Review retention, summary sync and external analysis before continuing. Only tool names and status are imported from tool records. Arguments, output and hidden reasoning are skipped. Text quoted directly in prompts and visible answers remains part of the conversation. The report counts imported, repeated, skipped, invalid and partial entries. You can retry an interrupted import. A recognized duplicate does not add independent evidence. Importing a transcript never executes its historical tasks.

## Optional lookups and feedback

Use MCP to trace a memory to its sources or report which memories the agent used. Invoke the plugin's `personal-memory` skill explicitly for these tasks. Routine conversations need no tool call.

The repository contains `packages/clumsies/mcp.json`. Authorize the host locally first. Make `clumsies` available on the host's PATH and keep `clumsiesd` beside it. The plugin alone grants no access.

```json
{"mcpServers":{"clumsies":{"command":"clumsies","args":["mcp","--host","codex"]}}}
```

`memory_recall` finds evidence, `memory_observe` records visible events, `memory_adopt` reports actual use and `memory_learn` proposes an inference grounded in observations. These tools cannot change permissions, erase experiences or claim that the user explicitly stated an inference.

## Configure optional analysis

Local rules can recognize some explicit instructions, feedback and facts, such as who develops a project and which technologies it uses. To find similar wording locally, turn on **设置 → 检索与保留 → 按意思查找记忆**. The initial model download is about 412 MiB. Embedding and reranking run on this computer.

For feedback classification or inference across experiences, configure either or both services below. Review how each provider handles personal data first.

| Service | Environment of the local daemon | Data the service may receive |
| --- | --- | --- |
| [SystemOne](../technical/ingestion#decision) | Set `CLUMSIES_SYSTEMONE_URL` to a Choice and Score endpoint and `CLUMSIES_SYSTEMONE_MODEL` to the model name. A fixed-model endpoint can omit the name. Set `CLUMSIES_SYSTEMONE_API_KEY` if required. | Feedback checks send excerpts from the goal, previous action, observed and expected results and the reply. Name ambiguity checks send only the first 480 characters of the current message and omit the candidate list. |
| Fact extraction | `CLUMSIES_EXTRACTOR_URL` for a Chat Completions endpoint, `CLUMSIES_EXTRACTOR_MODEL` for a model supporting JSON output, optional `CLUMSIES_EXTRACTOR_API_KEY` | An authorized user message and excerpts from up to two related experiences, including source identifiers, event times and summaries of goals, actions and results |

For a CPU-only SystemOne host, set `CLUMSIES_SYSTEMONE_MODE=background`. Local feedback rules decide whether to search further on this turn. The agent can continue while a review takes several seconds. The result can affect which experiences come to mind in future searches. If the queue fills, the service is unavailable or the daemon exits, the local decision stands.

The default mode, `inline`, suits endpoints that respond in tens of milliseconds. The daemon waits up to 100 ms or one quarter of the retrieval budget, whichever is shorter.

Background extraction first identifies entities and possible preferences. If at least two entity names match the current user message, the service rechecks permission and evidence versions before submitting the current excerpt, entity names, types and a reference time to extract relationships. This request omits checkout paths and repository fingerprints as metadata. Each request has a 60-second timeout. The prompt hook does not wait for extraction.

1. Close the desktop window and run `clumsies stop`. Set the variables for the process that starts `clumsiesd`. Use full HTTPS endpoints. Only loopback addresses may use HTTP. Omit user credentials, queries and fragments from URLs. Supply API keys through your local secret manager. The daemon sends them as Bearer tokens.
2. Run `clumsies --json status` in the same environment. The `system_one` and `extractor` fields show the configured origins. `system_one_mode` reports `background` or `inline` for the running daemon. A value of `null` means the service is unconfigured. A configured origin alone cannot confirm a successful provider response.
3. After signing in, open **设置 → 记忆权限**. Turn on **记录新对话** and **保留对话原文**. Check the recipients before enabling **允许外部服务分析对话**. This grant covers all configured services and conversations imported while authorized. Original sync and quoting have separate controls.
4. Disable **允许外部服务分析对话** to clear pending analysis. Messages already transmitted cannot be recalled. Restart the daemon after changing an endpoint, adding or removing a service, or changing either model. Any of these changes clears approval. Rotating a key alone preserves it.

The first desktop or command-line request can start the daemon. Check the startup environment and [daemon logs](../performance/observability-runbook) if the configuration is missing after a restart.
