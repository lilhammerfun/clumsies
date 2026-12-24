# Entity resolution

> [!WARNING]
> Experimental build. Do not use. This page is for isolated tests with synthetic data only.

One object can have several names, and a name can refer to several objects. Resolution connects each mention to a specific referent. Use the [CLI](../reference/cli) to split mistaken matches or merge duplicates.

## When a new node is warranted

Ask whether the passage identifies an object in its own right. These examples separate object identity from attributes and relationships.

| Statement | Representation | Effect on the graph |
| --- | --- | --- |
| “Glimpse uses Tauri.” | Two participants with roles in `uses` | Resolve each object independently and reuse known nodes |
| “Tauri is a desktop framework.” | `has_label` | Add a sourced label to Tauri |
| “Tauri’s license is MIT.” | `has_property` | Attach a named value to an identified subject |
| “Clumsies is also called Little Bear.” | `also_known_as` | Add another lookup name for the same object |
| “Suppose Glimpse uses Redis.” | Hypothetical mention | No established usage relationship |

People, projects and technologies share `Entity`. Its `kind` is open-ended metadata. Each attribute has evidence, dates and revisions of its own. Revoking an alias removes the lookup contributed by that source. If a later conversation treats the license itself as an object, it can participate in a relationship in that context.

### Locating an occurrence

In “Glimpse uses Tauri.” the span for `Glimpse` is $[0,7)$ and the span for `Tauri` is $[13,18)$. A `Mention` stores the participant index and half-open span with the evidence. Positions count Unicode scalar values. UTF-8 bytes and JavaScript UTF-16 code units can give the wrong offsets for text containing emoji.

An `anchor` identifies an object in the library. Introduction can use the observation ID and normalized name. Two distinct namesakes introduced in one message also need separate occurrence spans. `identity` can retain a verified upstream identity, such as a checkout fingerprint for two repositories with the same name. The host cannot arbitrarily set the library’s anchor. Renaming and reclassification can preserve the node ID.

## Reuse, introduce or defer

1. **Collect candidates.** Apply Unicode NFKC, lowercase and collapse whitespace. Preserve the distinction between `C`, `C++` and `C#`. HawDB pages through prefix matches before checking exact names, active aliases and established identities. Defer on an incomplete candidate set.
2. **Resolve the reference.** Reuse a unique match. Namesakes require an independent clue such as an established maintenance relationship. When both candidates fit, category, familiarity and model confidence cannot break the tie.
3. **Decide what to write.** Introduce an object when the statement identifies it independently and there is no match to reuse. Keep an unresolved observation for later clarification. Ambiguity alone gives no reason to create another namesake.

### Handling misspelled names {#spelling}

`names` considers spelling suggestions only when the first page of owner search is empty. Let $x$ be the normalized input, $\ell(x)$ its Unicode scalar count and $\alpha(x)$ the predicate that all characters are alphabetic. The fallback requires $\ell(x)\ge5$ and $\alpha(x)$. Alphabetic characters include Chinese ideographs.

RapidFuzz computes Damerau–Levenshtein distance. Let $\sigma$ be an edit sequence transforming $x$ into $y$. Inserting, deleting or replacing one character and swapping two adjacent characters each cost one operation. The distance is the minimum sequence length.

$$
d_{\mathrm{DL}}(x,y)=\min_{\sigma:x\to y}|\sigma|.
$$

HawDB uses the first two characters of $x$ to read up to 513 searchable rows. Reaching row 513 suppresses suggestions to avoid choosing from an incomplete set. Otherwise, let $C(x)$ contain the names from these rows. The filter is

$$
\begin{aligned}
 B(x)&=\{y\in C(x):\ell(y)\ge5,\\
 &\qquad\alpha(y),\ d_{\mathrm{DL}}(x,y)=1\}.
\end{aligned}
$$

Swapping the adjacent `s` and `p` turns `Glimspe` into `Glimpse` at distance $1$. The query `Climpse` is also at distance $1$ from `Glimpse`, but the first character differs and the prefix lookup excludes it. `C++` skips suggestions at the input check.

Results are deduplicated by node ID, sorted by display name and limited to five objects or the requested page size, whichever is smaller. Suggestions serve owner navigation only. Selecting a result creates no alias, merges no nodes and grants no new agent access.

## Two maintainers with the same name

One conversation contains “Lin maintains Clumsies” and “Lin maintains Glimpse.” The owner then says “Those are two different people named Lin.”

1. Automatic separation requires exactly two checkable references in that session and different objects on the other side of the relationships. Three namesakes or an unverifiable paraphrase need further evidence.
2. The original statements still support the maintenance relationships. The clarification qualifies identity only. Removing the original support cannot leave a maintenance fact backed solely by the clarification.
3. In a later session “the Lin who maintains Glimpse” has an independent clue. “Lin develops Beacon” remains ambiguous. A singular pronoun requires a unique suitable subject in the immediately preceding user statement.

If configured, SystemOne can help the background worker assess whether the current statement distinguishes namesakes. While the reference is ambiguous, the worker keeps other experiences out of that decision.

## Revising and undoing identity

A `Binding` links the previous revision, source and destination nodes, former names and any clarifying observation. The edit preserves the original words and effective date. The time the correction became known is recorded separately.

| Operation | Consistency check |
| --- | --- |
| Rename or reclassify | Check all active assertions of the source object, keep its ID and preserve former names |
| Split | Move a proper subset of assertions. An object with an authoritative upstream identity cannot be split this way |
| Merge | Include all active assertions of the source and choose a different target |
| Undo | Require a recoverable preceding binding. A later content correction must remain intact |

Each selected record carries the version the owner read. A stale version, a duplicate selection or an operation exceeding 512 items rejects the entire transaction. Read the affected relationships again before deciding how to proceed.

See `crates/memory/src/world/identity.rs` and `knowledge/binding.rs`. Under `crates/clumsiesd/src/personal`, look at `reading/entities.rs`, `world/mentions.rs` and `identity.rs` for search, spans and transaction handling. [Evaluation](./evaluation) counts false merges and duplicate nodes separately.
