# Code Review Instructions

> Use the build instructions in `README.md` and exercise both desktop and host entry points.

## Review Priorities

**CRITICAL (Block merge)**
- Security: path traversal, unsafe command construction, unbounded input, exposed secrets, or unnecessary session payload persistence
- Data loss: ignored write/transaction errors, incomplete rollback, or unsafe cross-database publication
- Runtime authority drift: duplicated MCP validation, a proxy that opens daemon state directly, or an Adapter fallback to a retired executable

**IMPORTANT (Requires discussion)**
- Missing test coverage for new behavior and failure paths
- Lock ordering, cancellation, blocking work, and transaction ownership are unclear
- Cross-platform correctness (HOME vs USERPROFILE, path separators, build target vs host OS)

**SUGGESTION (Non-blocking)**
- Naming clarity, code simplification

## Active runtime conventions

- Run `cargo fmt --all --check`, workspace tests and Clippy with warnings denied. Run the desktop checks and Vitest suite for every UI change.
- Only `clumsiesd` opens personal HawDB files. The Tauri shell, CLI and MCP adapter share the typed local bridge. A user session never selects another owner's database.
- MCP uses `clumsies mcp --host codex` over stdio. Keep stdout protocol-only. Never pass private messages, credentials or model output to logs.
- Cloud handlers authenticate the owner before reading or writing a library. Test stale edits, replay and offline deletion acknowledgments.

## Testing
- E2E tests must isolate HOME to a temp directory with cleanup trap
- Tests must not mutate the installed App, daemon, host config, or user database unless the test explicitly owns and restores that environment
