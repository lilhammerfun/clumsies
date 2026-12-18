# Command line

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

Supply `--as-of` or `--known-at` to follow a historical relationship. When you ask which database a developer’s project used, the same time constraints apply to the developer’s role and the database. A general `--historical` request without timestamps skips this second step to avoid joining unrelated periods.

The optional `memory_recall` MCP tool accepts `project`, `as_of` and `known_at`. The prompt hook supplies relevant context directly in regular conversations.
