# Correct and forget

> [!WARNING]
> Experimental build. Do not use. This page is for isolated tests with synthetic data only.

Suppose you asked for a short explanation and got another table. Find that conversation under **筛选记忆 → 对话** (conversations) and expand **检索记录** (recall history). Was the preference offered? Did its scope cover your question?

- If your preference says “Always use a table”, narrow its scope to comparisons.
- If you already made an exception for spoken explanations, check the matching words. An agent can receive a preference and still miss the exception.
- If the preference is missing, [check permissions and recall settings](../performance/observability-runbook).

## Inspect a node or a relationship

The graph shows active knowledge. In a “uses” relationship, the arrow points from the user of a technology to that technology. Select an object to see its immediate neighbors. Use the controls at the lower left to browse additional groups. Clear the search to return to the overview.

A library with recorded conversations can still have an empty graph. Select the conversation count at the bottom of the setup card to browse those records. When you open a conversation from a relationship, the original messages appear in the side panel and the relationship stays in view.

Search for Tauri and select its name to see its labels, aliases, and properties. Select a property to trace its source. To check why the agent thinks Glimpse uses Tauri, select the line between the two nodes and expand **查看原话** (original wording).

Each has its own **记忆历程** (memory history). The agent can encounter Tauri often while gradually forgetting that Glimpse uses it. Strength estimates how readily the memory comes to mind. Check the original wording to judge accuracy.

## Check the evidence

Search for a phrase from the request or choose **筛选记忆 → 偏好与要求**. Open the preference and read the statement and any restrictions in the right panel. Expand **适用条件** (conditions) to check when the instruction applies. **匹配词与例外** lists the terms that trigger or exclude it.

Choose **查看原话** to see the original words, then **打开对话** to read the conversation. If the memory has several sources, expand **记忆来源** first. A partial record only shows the saved excerpt. A summary cannot restore a message that was never saved, was deleted or has yet to sync to this computer.

[![The original conversation behind a preference for comparison tables](/source.png)](/source.png)

Choose **更多操作 → 更正记忆** to change the preference and its guidance. For example, ask for a short description of the constraints before the table. Review the terms under **标题、匹配条件与例外**. A question must match at least one term from each line. Any matching exception rules it out.

Choose **保存更正**. The next matching request uses the new version. Earlier versions appear under **版本记录**. The original conversation stays intact.

[![A corrected preference and its original wording](/correction.png)](/correction.png)

Check the project where the conversation took place against the one where the instruction applies. They can differ. See [Memory across projects](./projects).

## Choose what changes

| Goal | Action and effect |
| --- | --- |
| Keep a one-off preference in its original conversation | Choose **更多操作 → 只限这次** and confirm. This option is available for a preference or instruction tied to one conversation unless it has been revoked or its project needs confirmation |
| Pause a preference | Choose **更多操作 → 撤销记忆**. Find it under **筛选记忆 → 已撤销** and choose **更多操作 → 恢复使用** to restore it |
| Prevent automatic deletion | Choose **保护这条记忆** or **保护这段对话** under **更多操作**. Protect the experience to preserve original messages |
| Remove original messages | In an unprotected experience, choose **更多操作 → 仅删除原文**. The summary and related memories remain and can contain excerpts |
| Remove an entire experience | **更多操作 → 删除对话** removes the summary, original messages and related recall history. Clumsies reviews associated memories against any remaining evidence |
| Remove a memory and all its versions | **更多操作 → 删除记忆** leaves the original conversations in place. Delete the associated experiences separately if needed |

**Deletion is permanent.** With sync on, other devices learn of the deletion when they next sync. Files that Codex or Claude Code saves independently remain outside Clumsies.

## Set a time limit and review retention

Under **设置 → 检索与保留**, set **检索时间上限** to the most time you are willing to wait for recall. The default is 300 milliseconds. Searches finish early once they find enough information. If you flag an omission, Clumsies can search more widely within that limit. Zero pauses recall and automatic cleanup.

To check a specific record, choose **更多操作 → 检查能否找回**. This check never deletes content. An unsuccessful manual check does not count toward automatic cleanup.

Automatic cleanup (**自动清理长期找不到的内容**) is off by default. Clumsies evaluates original messages, summaries and memories separately. Turning off recording, recall or sync pauses cleanup. A successful sync within the last five minutes must confirm a single device on the account.

The same version and time limit must have failures with at least two distinct cues on three UTC dates in the past 30 days and no success. Protected records and active explicit instructions stay. [See the full criteria](../technical/retention).

## Control what leaves the device

Under **设置 → 记忆权限**, control recording, retention of originals, recall, quoting and feedback analysis. Use [设置 → 语言模型](./agent-runtime#model) to authorize knowledge extraction separately. Turning off recording or original retention pauses extraction. Test and authorize the model again to resume.

- Turn off **记录新对话** to stop recording. Authorized apps can still look up memories. Clumsies stops storing new experiences, query fingerprints and recall history. Imports and automatic cleanup pause.
- **设置 → 账号与同步** controls sync. By default, Clumsies syncs memories, summaries and source information. Summaries can contain excerpts. Enable **同步对话原文** to include original messages, including those already saved locally. Turning it off stops future transfers and leaves existing copies in place.

Sync sends the data you select to the Clumsies cloud. A privileged server or device administrator can read stored content. Signing out clears the login credential and retains the library and locally saved model connection. Use separate operating system accounts on shared computers.
