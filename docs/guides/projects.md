# Use memory across projects

> [!WARNING]
> Experimental build. Do not use. This page is for isolated tests with synthetic data only.

Suppose you ask for comparison tables in Orion (星河) and for short conclusions in Dawn (晨光). Both instructions can stay in one personal library. When you ask for a comparison while working in Dawn, Clumsies looks for Dawn's instructions. If you explicitly ask about Orion, the lookup follows Orion.

## Check the source and the target

Open the memory and review its project, conditions and source messages. The examples below are all statements made while working in Orion.

| What you say | What Clumsies records | When comparing options in Dawn |
| --- | --- | --- |
| “I like seeing the table first.” | A preference expressed in Orion with no project explicitly specified | Does not carry over automatically |
| “In Dawn, use prose for comparisons.” | An instruction for Dawn, observed in Orion | Follows the Dawn instruction |
| “Start comparisons with a table across all projects.” | An explicit default for all projects | A more specific conflicting instruction for Dawn takes priority |

When you ask in Dawn to “compare two database options using Orion as an example,” Clumsies can supply facts about Orion’s database. Dawn’s instructions still govern the comparison.

To correct an instruction, choose **更多操作 → 更正记忆** and select a known project under **适用项目**, enter a project name or explicitly select **所有项目**. If “this project” could not be resolved, check the original message before assigning it. Upgrading an old library leaves missing project information unspecified.

The Codex and Claude Code integrations use the host's explicit project information when available. When given a working directory, the local integration looks for a Git checkout. Common HTTPS and SSH URLs for the same origin can identify the same project, including linked worktrees. When no origin is recognized, the directory matters. Distinct repositories with the same name require their respective identifiers.

The integration derives a display name and an opaque identifier locally. Project fields omit full paths, remote URLs and credentials. Paths typed in a message remain part of the original. Imported files supply metadata only. Clumsies does not visit directories named by the import.

## Follow a relationship

Search the graph for a technology such as Tauri. Select it to find projects that use it, then select a project to see its database. Finding a fact about another project does not activate that project's writing preferences.

Select the **数据库** (database) connection. Open **查看原话** (original wording) to check the original wording if the transcript is still available. Open **版本记录** (version history) to compare the earlier and corrected statements.

On the computer where you asked the question, go to **筛选记忆 → 对话**, select that conversation and expand **检索记录** (recall history). If Clumsies supplied a memory, select **查看具体内容** (show details) to check the version the agent received.

Deleting the only conversation supporting a memory can invalidate it. Deleting just the transcript can preserve the summary and memory. See [Correct and forget](./memory).

## Review relationships and versions

Select a project, person or technology in the graph, or search for its name in the top bar and select the result. The side panel lists related memories. In **筛选记忆**, use **事实** for factual relationships and **待确认** for interpretations that need review.

- If Wang Wei develops Orion and maintains Dawn, a question about the project he develops follows the developer relationship. A comparison of databases across all projects can include both projects without adopting either project's writing instructions. The response has time and item limits. Search for a project by name and review its related memories to check the full list.
- Orion can use both HawDB and Tauri. A later statement that Orion stopped using HawDB ends only that usage relationship. Equally supported, conflicting accounts of one fact are withheld from ordinary recall. Review the sources and correct or revoke an outdated entry.
- Orion starts with SQLite, switches to HawDB and returns to SQLite. Importing the three dated statements out of order preserves each interval and the separate sources for the two uses of SQLite. **已被后续陈述取代** means a later statement replaced this value. An import cannot restore a memory you manually revoked.
- Change an instruction's project from Orion to Dawn. The instruction now appears under Dawn, while the source conversation still identifies Orion. **版本记录** shows the old project and effective interval. Use [historical queries](../reference/cli) to distinguish the date of a change from the date a late import made it known. A month given in a decision is preserved without assigning it a particular day.

## Try it in a test account

Use a separate signed-in account with recording, retrieval and the `demo` host enabled. See [Installation](../quickstart/) for the local test setup. The following commands write synthetic Chinese examples to the test library. When running from source, replace `clumsies` with `target/debug/clumsies`.

```sh
echo '以后在这个项目里比较方案，先给我表格。' | clumsies observe --actor user --project 星河 --host demo --session review --event preference
echo '王伟开发星河。星河的数据库是 HawDB。' | clumsies observe --actor user --project 晨光 --host demo --session design --event facts
echo '请比较两个方案' | clumsies recall --project 晨光 --host demo --session checks --event dawn
echo '请比较星河项目的两个方案' | clumsies recall --project 晨光 --host demo --session checks --event orion
echo '王伟开发的项目用了什么数据库？' | clumsies recall --project 晨光 --host demo --session checks --event storage
```

The two writes should report one instruction and two facts under `affected`, respectively. The first query should omit Orion's table instruction from `hits`. The second should include it. For the third, the database fact's `via` should reference the developer relationship. Check participants, source records and dates with `clumsies detail ID`. Retry the same event with the same identifier. Use a new `--event` for a different query.

Local rules recognize a limited set of explicit statements. Quotes, hypotheticals, ambiguous names and complex conditions may only appear in the experience. Optional [background analysis](./agent-runtime) can make mistakes. A single model interpretation remains a candidate until independently supported or corrected by the owner.
