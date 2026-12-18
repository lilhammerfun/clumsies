# Troubleshooting

Verify the account, device and current revision. Collect the error code, time, version and request ID. Remove usernames, paths, prompts, original records, tokens and connection strings before sharing diagnostics.

## The local service does not respond

Run `./clumsies status` from the program directory or `target/debug`. If using `CLUMSIES_HOME`, use the same absolute directory for every entry point. Unix directories must be private to the owner. Close the window, run `./clumsies stop`, then `./clumsies status`. A null library means the service is running and needs sign-in.

The paths below apply to release builds. Debug builds use a separate daemon and session. Replace `Personal` with `Personal Dev` for debug logs.

| OS | Default log |
| --- | --- |
| macOS | `~/Library/Application Support/Clumsies/Personal/clumsiesd.log` |
| Linux | `$XDG_DATA_HOME/Clumsies/Personal/clumsiesd.log`, rooted at `~/.local/share` by default |
| Windows | `%LOCALAPPDATA%\Clumsies\Personal\clumsiesd.log` |

With a custom directory, open `clumsiesd.log` under `CLUMSIES_HOME`. Restart the daemon to apply `CLUMSIES_LOG`. Verify that the CLI and daemon come from the same installation. Reconnect a host after moving its executable.

## A preference did not influence an answer

1. Check the host event under **筛选记忆 → 对话** (conversations). If missing, verify host access, hook trust, observation permissions and the account.
2. Inspect **检索记录** (recall history). Check the target project, scope, exceptions, version dates, recall permission and the time limit. A project mentioned as an example can supply facts without supplying instructions. An offer alone cannot establish adoption.
3. Inspect `library.index`. Keyword search remains available while local models load. Rebuild a broken index with `./clumsies rebuild` and wait for `ready` and zero `pending`. Rebuilding cannot recover deleted originals.
4. For missing quotations, check retention on the source device, original sync on both devices and permission for the host to quote.

## Sync has not completed

Run `./clumsies sync`. `pending` counts local changes awaiting upload. `pending_devices` counts devices behind the current revision. Check `last_error` and ensure the devices are online, signed in with the same account and method and syncing. Sign in again after session expiration.
