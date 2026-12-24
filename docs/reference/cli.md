# Command line

> [!WARNING]
> Experimental build. Do not use. This page is for isolated tests with synthetic data only.

The examples assume `clumsies` is on PATH with `clumsiesd` beside it. From source use `target/debug/clumsies` or its Windows `.exe`. Run `clumsies <command> --help` for flags. Add `--json` for compact output. Check the exit code and stderr on errors.

## Connect and inspect

```sh
clumsies status
clumsies login --email you@example.com
clumsies list instructions
clumsies list search --search 'comparison' --limit 20
clumsies list experiences
clumsies sync
```

Replace the example address and enter the six-digit code when prompted. Alternatively run `clumsies login --provider google` or `clumsies login --provider github` and open the link on this computer. The first successful sign-in registers your account. Use the same method on every device. `status` starts the daemon on demand. `logout` clears the local credential and attempts to revoke the server session. `stop` terminates the daemon. A later client can restart it.

## Work with reviewed versions

Replace capitalized arguments with the values from `list` or `detail`. If the version has changed, review the latest document before retrying.

| Purpose | Command |
| --- | --- |
| Inspect linked records | `clumsies detail ID` |
| Read a retained original | `clumsies source EVENT_ID`, then `--version ORIGINAL_VERSION --offset NEXT` for another page |
| Revoke or reinstate | `clumsies revoke ID VERSION`, `clumsies resume ID VERSION` |
| Protect | `clumsies protect ID VERSION`, add `--off` to remove protection |
| Correct | `clumsies correct ID VERSION` reads a complete `meaning` object from stdin. Copy `document.fact.data.current.meaning` from the detail |
| Evaluate retention | `clumsies assess ID VERSION --cue 'cue'` does not release content or accumulate failures. With observation enabled, a successful check protects the version |
| Release originals permanently | `clumsies release EXPERIENCE_ID VERSION` |
| Delete a record permanently | `clumsies delete ID VERSION` |
| Change the ceiling | `echo '{"budget_ms":250}' \| clumsies configure` merges the supplied fields |
| Rebuild the index | `clumsies rebuild`, then inspect `status` |

## Distinguish people with the same name

Run `clumsies nodes Lin` to find possible matches. Use `clumsies node NODE_ID` to list the statements about one person and `clumsies detail ID` to check the source of each statement. If a page has a `next` offset, pass it to `--offset NEXT`. Similar spellings are search suggestions only.

If two statements refer to different people, select the statement that belongs to the second person. Replace the placeholders with the reviewed identifiers and version in a POSIX shell.

```sh
echo '{"from":"NODE_ID","action":{"op":"split"},"statements":[{"id":"ID","version":"VERSION"}]}' | clumsies identity
```

The response contains the new `node` and the updated `statements`. To undo the latest change, use that node as `from`, keep the returned `statements`, and set `action` to `{"op":"undo"}`. If any version has changed, review the statements again. A change to the original object's name or type prevents undoing a split. If both objects still refer to the same thing, merge the new object into the original to keep its current name and type.

To merge duplicates, use `{"op":"merge","into":"TARGET_NODE_ID"}`. To rename an object, use `{"op":"rename","name":"New name"}`. Include `kind` in the rename action to correct its type. Merge and rename require every active statement on the source object. A split takes only the subset to move. Up to 512 statements can be changed together. Changes sync with your library and preserve the original conversations.

## Integrate and report

`connect codex` and `connect claude` update [host files](../guides/agent-runtime). Use `disconnect` with the same host to revoke the grant. `import FILE.jsonl` reads only that file.

`prompt` observes and recalls. `observe` records one event. `recall` performs a separate lookup. Add `--historical` for past facts or `--quote` for a permitted quotation. These commands take text on stdin and require `--host`, `--session` and a stable `--event`. Reuse the ID for retries. `adopt` reads an array of references actually used and `learn` reads a proposal grounded in observations. See the [cross-session example](../quickstart/).

## Project and history lookups

`prompt`, `observe` and `recall` accept `--project NAME` for the project where the conversation takes place. The text can name a different project. Omitting the argument does not turn the shell's working directory into a project. See [Memory across projects](../guides/projects).

| Option | Effect |
| --- | --- |
| `--historical` | Treat the returned material as historical context |
| `--as-of MILLISECONDS` | Select statements valid at this time. Intervals include their start and exclude their end |
| `--known-at MILLISECONDS` | Limit evidence and changes to what the library knew at this time. This also sets the effective time when `--as-of` is absent |

Use nonnegative Unix milliseconds. Combining the two timestamps can answer “As of last week, which decision did we believe held last month?” Results include `period` for valid and recorded time, `historical` for historical use, `claim` for the relationship, participants and applicability, `sources` for observations and `via` for a verified intermediate statement. Reading an original still depends on permission and retention.

Use `--as-of` or `--known-at` to follow more than one historical relationship. The same time constraints apply to each step. With `--historical` alone, retrieval stops after the first relationship to avoid combining records from different periods.

The optional `memory_recall` MCP tool accepts `project`, `as_of` and `known_at`. The prompt hook supplies relevant context directly in regular conversations.

See [historical queries with two dates](../technical/graph#time) and [how to read a retrieval trace](../technical/retrieval#trace).
