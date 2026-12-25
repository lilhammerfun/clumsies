# Connect an agent

Sign in and open **设置记忆空间**. Connect an app to supply conversations and a language model to extract entities and relationships. Each account has its own permissions on each device.

[![The setup card after connecting Codex and before connecting a model](/setup.png)](/setup.png)

## Use live conversations

1. Choose Codex or Claude Code, review the target file and select **允许接入**. If the graph is visible, open **设置 → 接入与导入** from the avatar menu.
2. If the app asks for approval, verify that the command runs `clumsies hook` from your local installation before allowing it. Previously trusted commands need no further confirmation.
3. With **记录新对话** (record conversations) enabled, ask a question in the app. In Clumsies, select **筛选记忆 → 对话** and find the question. If recall is enabled, open **检索记录** to see which memories Clumsies offered. The list can be empty when nothing matched.

If you move Clumsies, choose **重连** to update the command path. Choose **断开** to stop access. [Manage existing memories](./memory) separately.

| Host | Default file | Root override |
| --- | --- | --- |
| [Codex](https://developers.openai.com/codex/hooks/) | `~/.codex/hooks.json` | `CODEX_HOME` |
| [Claude Code](https://code.claude.com/docs/en/hooks) | `~/.claude/settings.json` | `CLAUDE_CONFIG_DIR` |

Clumsies preserves unrelated settings. With recall enabled, the host calls the local service through `UserPromptSubmit`. The service checks the account, permissions and applicability of each match. The host receives relevant memories in `additionalContext` before the first model request of the turn. This works without a plugin, a skill or an MCP server. The conversation can continue if the hook is unavailable.

With recording enabled, consecutive prompts in the same session can refer back to an unchanged preference by its revision. A `SessionStart` event on resume or compaction clears those references. The next matching prompt receives the text again. Previously supplied text can remain in the host's conversation history.

When recording is allowed, Clumsies saves tool status and the visible final answer if the host supplies them. Whether the agent used a memory requires separate evidence.

See [Memory across projects](./projects) for project identity and instruction scope.

## Connect a language model {#model}

1. Choose **连接模型** or open **设置 → 语言模型** from the avatar menu. If extraction is paused, enable **记录新对话** and **保留对话原文** under **记忆权限**.
2. Choose DeepSeek, OpenAI or a custom OpenAI-compatible service. Enter the model ID and API key. Leave the key blank if the custom service needs no authentication. Enter the service root, a URL ending in `/v1`, or the full Chat Completions URL. Clumsies completes the path for the first two options. Use HTTPS when available. HTTP is limited to loopback addresses and private IP addresses you explicitly approve. It sends the key and messages in clear text.
3. Select **测试连接**. Clumsies checks whether the model can identify both entities and the relationship in a fictional example. The test may incur charges. It sends no conversation content and adds nothing to the graph.
4. Verify the model and destination. Choose **仅处理新消息** to process new messages only. To include older messages, review the counts, enable the history switch and choose **启用并处理已有对话**. The provider may charge for usage.

Under **设置 → 语言模型**, you can process outstanding conversations, retry failed messages, switch models or disconnect. Disconnecting cancels pending work and removes the key saved through the desktop app. Existing memories remain. Data already sent cannot be recalled.

**Why is the graph empty after recording a conversation?** Conversations supply evidence. Only active relationships appear as edges. A relationship suggested by a model may need support from a second independent conversation. Check the connection and extraction progress in settings, then search for conversations or pending suggestions.

## Import a file

Choose **设置 → 接入与导入 → 导入会话** and select one Codex or Claude Code JSONL transcript. Review retention, summary sync and feedback settings before continuing. The extraction model receives imported messages only when you explicitly include existing conversations. Only tool names and status are imported from tool records. Arguments, output and hidden reasoning are skipped. Text quoted directly in prompts and visible answers remains part of the conversation. The report counts imported, repeated, skipped, invalid and partial entries. You can retry an interrupted import. A recognized duplicate does not add independent evidence. Importing a transcript never executes its historical tasks.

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
| Knowledge extraction | [Connect in the app](#model) or preset `CLUMSIES_EXTRACTOR_URL`, `CLUMSIES_EXTRACTOR_MODEL` and optionally `CLUMSIES_EXTRACTOR_API_KEY`, then test and authorize in the app | An authorized user message and up to two related, authorized user messages, each limited to 1,400 characters, with source IDs and event times |

For a CPU-only SystemOne host, set `CLUMSIES_SYSTEMONE_MODE=background`. Local feedback rules decide whether to search further on this turn. The agent can continue while a review takes several seconds. The result can affect which experiences come to mind in future searches. If the queue fills, the service is unavailable or the daemon exits, the local decision stands.

The default mode, `inline`, suits endpoints that respond in tens of milliseconds. The daemon waits up to 100 ms or one quarter of the retrieval budget, whichever is shorter.

Background extraction first identifies entities and possible preferences. If at least two entity names match the current user message, the service rechecks permission and evidence versions before submitting the current excerpt, entity names, types and a reference time to extract relationships. This request omits checkout paths and repository fingerprints as metadata. Each request has a 60-second timeout. The prompt hook does not wait for extraction.

On macOS and Linux, desktop launches can read `~/.config/clumsies/systemone.env`. Use one literal `NAME=value` per line, optionally prefixed with `export`. Only the four SystemOne variables above are accepted. Keep the file private to your user account with mode `0600`. Setting any of these variables in the process environment bypasses the entire file to keep credentials bound to their endpoint. Custom `CLUMSIES_HOME` instances and isolated previews skip the file too. On Windows, use process environment variables.

1. Close the desktop window and run `clumsies stop`. Save the file or set the variables for the process that starts `clumsiesd`. Use full HTTPS endpoints. Only loopback addresses may use HTTP. Omit user credentials, queries and fragments from URLs. Supply API keys through your local secret manager. The daemon sends them as Bearer tokens.
2. Run `clumsies --json status` after signing in. Check `system_one` and `system_one_mode` for the feedback service and mode. A configured `model` includes its origin, name, authorization and task counts. Only an enabled model appears in `extractor`.
3. Under **设置 → 记忆权限**, turn on **记录新对话** and **保留对话原文**. For SystemOne, verify the destination and enable **分析对话反馈**. Background review covers new replies from connected hosts. Inline review can also use imports. [Authorize extraction separately](#model).
4. Turn off **分析对话反馈** to stop SystemOne reviews. Restart the daemon after changing a preset URL or model and review the affected authorization. Rotating only the key preserves approval.

The first desktop or command-line request can start the daemon. Check the startup environment and [daemon logs](../performance/observability-runbook) if the configuration is missing after a restart.
