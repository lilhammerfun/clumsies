# Storage and sync

> [!WARNING]
> Experimental build. Do not use. This page is for isolated tests with synthetic data only.

After a correction on computer A, the next lookup must honor the change even if the vector index is behind. Computer B may still be offline. To explain different answers, check local commits, index progress and account sync separately.

## What HawDB stores locally

Each library has a separate HawDB directory with `clumsiesd` as its writer. The personal edition uses HawDB 0.48.0 for records, native graph links, full-text search and vector retrieval. The cloud uses PostgreSQL. Devices exchange versioned logical records.

| Data | Access | Recovery |
| --- | --- | --- |
| `library` and `records` | Library, device, permissions, content, versions, tombstones and progress | Required for recovery |
| Entity names, roles and evidence links | Lookup by name, alias, role or source | Derived from surviving records |
| `memory_words` and `advice` | `cjk_ngram` full-text search and active instruction lookup | Rebuildable |
| `index_queue` and `analysis_queue` | Pending IDs, versions and order. Workers reread the records they need | A queued job proves nothing about the proposed assertion |
| `recalls`, `offers` and `capacity` | Local searches, delivered references and timed access to individual forms | Device history. Sync cannot reproduce a different device’s trace |

### Record encoding

A `Document` contains `id`, `version`, `changed_at` and `fact`. Here `Fact` is the payload enum for observations, originals, experiences and knowledge, among others. It confers no verification status on a statement.

The service serializes JSON with a 1 MiB limit per document. At 4096 bytes it starts using lossless Zstandard level 3. The `digest` is SHA-256 over uncompressed bytes. Reads limit decompression, verify the digest and check the embedded ID and version against the row. A valid checksum establishes content integrity. An assertion still needs evidence.

Originals are retained separately. Each event keeps at most 512 KiB of text, ending on a UTF-8 boundary and marked `partial` if truncated. Source reads return up to 4096 characters per page. A continuation must include the version from the preceding page. Restart after a version change to avoid splicing two texts into a quotation.

## What must commit together

Consider a correction from “Glimpse uses SQLite” to “Glimpse uses SQLite only in tests.”

1. The client supplies the record ID and the version it read. A later correction prevents a stale overwrite.
2. The local service creates a revision while retaining the earlier evidence and history. It updates content, searchable text, status, local sequence and pending sync state in `records`.
3. Relationships, names and aliases, scope, full-text entries and pending jobs change in the same transaction. Failure rolls everything back, including pending uploads.
4. Model computation and network calls run outside the transaction. An index result carries the version it saw. Even when an older vector matches well, delivery checks the current scope.

`current`, `previous` and `supersedes` trace revisions. `based_on` leads back to observations. Removing a source requires a reverse lookup of affected assertions. Deleting only an index leaves the underlying content available for rebuilding. Use [memory and conversation controls](../guides/memory) to remove it.

## How cloud sync acknowledges a page

Axum receives `POST /v1/sync`. SQLx accesses the `personal` schema in PostgreSQL. The authenticated session supplies the account. `accounts` and `identities` maintain sign-in identities, `devices` tracks progress, and `personal.records` holds permitted records per account.

| Field | Meaning |
| --- | --- |
| `device`, `cursor` | Device making the exchange and the last server position committed locally |
| `include_originals` | Whether to exchange original text. Off by default. Tombstones still propagate |
| `changes[].base` | Last known server version. Can be absent on creation |
| `changes[].document` | Record and version being submitted |
| `accepted`, `conflicts`, `changes` | Specific accepted versions, conflicting records to reconcile and changes to receive |
| `more`, `pending_devices` | Whether another page is available and how many devices still need to acknowledge progress |

Each batch holds at most 40 objects. The request limit is 4 MiB. Deletions come first. The server orders changes per account. The device commits received records and the cursor together, then acknowledges that durable position on its next exchange. A network interruption leaves a committed cursor from which to resume.

### A second edit during transmission

Both A and the server hold `v1`. A sends `v2`. Before a reply arrives the owner edits it to `v3`. The acknowledgment covers only `v2`. A must keep `v3` pending and use the acknowledged version as the basis for the next exchange. Clearing pending state by record ID alone would lose `v3`.

If A and B independently make incompatible offline corrections, the library retains both sets of evidence and suspends default use pending clarification. Tombstones take precedence over late copies. An offline device has to reconnect before its handling of a deletion can be confirmed.

## A summary without its source

Defaults keep originals locally, disable verbatim quotation by agents and omit original text from sync. These are separate permissions. Summaries can contain short phrases. Enabling original sync can fetch surviving originals. Disabling it leaves previously transferred copies in place. Rebuilding an index cannot recover a deleted original.

```sh
clumsies status
clumsies sync
clumsies status
```

Run on a signed-in device with sync enabled. `status` can start the local service. `sync` actually exchanges authorized changes. Compare sync state and indexing progress, then use [troubleshooting](../performance/observability-runbook) to distinguish network failure, a missing local copy and a deleted source. Inspect individual records by ID.

See `crates/clumsiesd/src/personal/store/records.rs`, `cloud/sync.rs` and `cloud/merge.rs`. Protocol types live in `crates/memory/src/sync.rs` and server handlers in `crates/server/src/app/sync`.
