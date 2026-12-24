# Evaluating memory

> [!WARNING]
> Experimental build. Do not use. This page is for isolated tests with synthetic data only.

A missing maintainer can result from a missing relationship, a false merge, the wrong historical interval or a retrieval deadline. Separate checks locate the failing step.

## Fixed corpus and input paths

The desktop installer omits the test harness. Inspect the fixture directly or [run the suite from source](#reproduce).

[Inspect the 23 synthetic inputs and labels](/technical/quality.json). This fixture covers five sessions, 15 expected assertions and eight inputs that should add no separate assertion. The positive examples label 27 mentions of 11 objects. The fixture contains no personal conversations. It includes expected values and cannot be imported as a host JSONL log.

Each `links` pair holds an identity label and the literal spelling in the message. Two people written as “林然” have labels `lin-a` and `lin-b`. The test compares identity across occurrences. Generated IDs need not equal the labels.

- **`live`** submits individual events in order and then imports the same inputs twice.
- **`import`** creates a separate empty library, imports the events and replays them once.

Both use temporary HawDB libraries with external judgment and extraction disabled. Replays must return duplicates. Each library must still contain 23 observations, and both paths must assign the same identities.

## Reading the metrics

### Extraction precision and recall {#extraction}

Score each path independently. Let $A=15$ count expected assertions, $W$ count assertions attributed to these observations, and $T$ count matches. `evaluate` groups assertions by supporting observation. Each positive case can match at most once. Extra copies and writes on negative examples increase $W$ without increasing $T$. A match requires an active assertion with the expected predicate, participant roles and names, conditions and attributes.

$$
\begin{aligned}
 P&=\frac{T}{W},\qquad R=\frac{T}{A},\\[4pt]
 F_1&=\frac{2T}{W+A}.
\end{aligned}
$$

`extraction_precision` reports $P$. Derive recall $R$ and the harmonic mean $F_1$ using the total hits $T$ across relationships and metadata. With no writes, precision has a zero denominator and is undefined. Here $A>0$, so in that case $R=F_1=0$.

| Same 15 labels | Precision | Recall | Harmonic mean |
| --- | ---: | ---: | ---: |
| All hits plus one hypothetical write | $15/16$ | $1$ | $30/31$ |
| One correct write and no others | $1$ | $1/15$ | $1/8$ |

The second extractor has higher precision and misses 14 facts. The checks below apply independently to each path.

| Check | Count | Passing condition |
| --- | ---: | --- |
| `directed_relation` | 12 | Predicate, roles, names and conditions match. Reversing direction or losing a condition fails |
| `metadata` | 3 | A label, property and alias belong to the right objects |
| `no_false_assertion` | 8 | Questions, hypotheticals, ambiguity and restatements add no unsupported assertions |
| `source` | 15 | The correct observation and every participant span reproduce the original words |
| `entity_link` | 16 | The first mention of each object is a reference. The remaining $27-11$ must link correctly |
| `duplicate_free` | 46 pairs | Comparable mentions of the same object resolve to one ID |
| `merge_free` | 7 pairs | Namesakes and different names made similar by removing punctuation remain distinct |
| `corrected_recall` | 2 | Each project retrieves its own maintenance relationship and excludes the other namesake |

### Did one person become two nodes? {#identity}

For mention $i$, let $g_i$ be its annotated identity, $v_i$ the resolved node or $\bot$ if missing, and $f(i)$ the first occurrence of the same identity. `entity_link` scores only later mentions.

$$
L_i=\mathbf{1}[v_i\ne\bot\land v_i=v_{f(i)}].
$$

The indicator $\mathbf{1}[\cdot]$ is $1$ when the condition holds and $0$ otherwise. A missing first reference cannot be replaced by a later successful match. The fixture gives $27-11=16$ checks.

Pairwise tests use a different denominator. Let $U$ contain pairs with $i<j$ and both nodes resolved. The comparison key $c_i$ keeps only letters and numbers from the normalized spelling. $D$ contains pairs with the same identity. $M$ contains distinct identities with confusable spellings.

$$
\begin{aligned}
 D&=\{(i,j)\in U:g_i=g_j\},\\
 M&=\{(i,j)\in U:g_i\ne g_j,\\[-2pt]
 &\hspace{5.8em} c_i=c_j\}.
\end{aligned}
$$

`duplicate_free` requires one node per identity. `merge_free` requires different nodes for different identities that share a comparison key. Their pass fractions are

$$
\begin{aligned}
 p_D&=\frac{\sum_{(i,j)\in D}\mathbf{1}[v_i=v_j]}{|D|},\\[6pt]
 p_M&=\frac{\sum_{(i,j)\in M}\mathbf{1}[v_i\ne v_j]}{|M|}.
\end{aligned}
$$

With all mentions resolved, $|D|=46$ and $|M|=7$. Assigning both maintainers named Lin to one node could pass every within-person check and fail the cross-person pairs. Missing nodes shrink $U$. A fraction with no comparable pairs is undefined. Read denominators alongside `entity_link` and source coverage.

### Correct storage can still yield a missed answer

Suppose `merge_free` and `entity_link` pass but `corrected_recall` returns $1/2$. Identify the failing project, then inspect `record.reason`, `stages`, `examined` and `offered` for that query. The aggregate score cannot tell you whether the failure was a false merge, a filtered candidate or a timeout. Preserve the first outcome alongside retries.

## Does negative feedback recover the omission? {#comparison}

`missed_technology` starts with a target mentioned three weeks earlier, Tauri, and five newer distractors, Rust, React, TypeScript, Vite and HawDB. The first ordinary lookup returns at most five items. The test first establishes that it actually missed the target.

| Step | Held constant | Expected outcome |
| --- | --- | --- |
| The agent answers and the user rejects it | No new Tauri statement, no target revision | The rejection is attributed to the recent action |
| Read-only control with the normal policy | Same question and library | The target remains absent with a 40 ms allowance |
| Expanded lookup | Same original target and version | 120 ms allowance, `previous` points to the first lookup and the original target is offered |
| Report adoption and observe acceptance | Two distinct events | Check `agent_adopted` separately from `user_accepted` |

Let $t_i$ identify a target record and version. Let $O_i$ and $E_i$ be the sets of references offered by the ordinary control and expanded lookup. Across $N$ paired queries, the change in target coverage is

$$
\begin{aligned}
 h_i(S)&=\mathbf{1}[t_i\in S],\\[3pt]
 \Delta&=\frac{1}{N}\sum_{i=1}^{N}\bigl(h_i(E_i)-h_i(O_i)\bigr).
\end{aligned}
$$

This case checks one recovery. When it passes, $N=1$, the control scores $0$, the expanded lookup scores $1$ and $\Delta=1$. One case cannot establish population accuracy. Adoption and acceptance require their own events.

Expansion changes cues, candidate range, ranking and output limit together. To isolate the effect of 80 additional milliseconds, hold the other variables constant. Vary only the allowance and report coverage, deadline frequency and the latency distribution.

## Reproduce from personal-edition source {#reproduce}

These commands require a source tree containing `crates/clumsiesd/src/personal/tests/quality.rs`. Install the project’s Rust toolchain and Bun, then run from the repository root. The first build may download dependencies.

```sh
bun run verify:memory
cargo test --locked -p clumsiesd --lib personal::tests::world:: \
  -- --nocapture --test-threads=1
cargo test --locked -p clumsiesd --lib personal::recall::capacity::tests:: \
  -- --nocapture --test-threads=1
```

The first command reports `live`, `import` and `feedback` with failing case IDs. The second exercises project authority, common snapshots and all six import orders of a SQLite, HawDB, SQLite history. The third checks changes to budgets, device counts and retained sources. Inspect the exit status, failing names and denominators.

### Check extraction boundaries

These tests pass fixed model outputs to the parser. They check dropped conditions, ambiguous subjects and role reversal in inverse descriptions. Run them locally to isolate parsing errors before measuring a provider.

```sh
cargo test --locked -p clumsiesd --lib personal::analysis::extractor::tests:: \
  -- --nocapture --test-threads=1
```

## Evaluate models separately {#systemone}

The **SystemOne** test uses eight synthetic replies. Two omissions should trigger expansion and six controls should not. It checks assessment, emotion, false expansions, missed expansions and missing responses separately. An outcome that deviates from a prediction should score higher for surprise than a matching outcome. Always predicting rejection would catch both omissions while expanding on every control.

With `CLUMSIES_SYSTEMONE_URL` and the service’s credentials configured, `bun run verify:systemone` sends these samples to that endpoint. The offline suite makes no such request. Read the elapsed time alongside the judgment. A correct response in isolation can still miss the [live classification deadline](./ingestion#decision).

| Cases | What to compare |
| --- | --- |
| `omission`, `frustrated` | Both answers omit cost and should expand retrieval. Only the second explicitly conveys frustration |
| `external`, `correction` | Anger at an external outage and a direct correction both avoid expansion but require different handling |
| `approval`, `follow_up` | Neither approval nor a request for an explanation constitutes rejection |
| `expected`, `unexpected` | Both predict a two-minute upgrade. The actual times are two and ninety minutes. The latter should score higher for surprise |

Report missing responses separately. If both omissions time out and all six other judgments are correct, scoring only returned answers gives $6/6$. Coverage is $6/8$, and neither case requiring expansion received a usable judgment. What the user sees next also depends on [local feedback rules](./ingestion#feedback).

### False and missed expansions {#expansion-errors}

Run `bun run verify:systemone:full` in the source tree to send synthetic inputs to the configured analysis endpoint. After eight base cases pass, the command checks three feedback sets and 16 reference cases under `crates/clumsiesd/src/personal/tests/analysis/`.

| File | Should expand | Should not expand |
| --- | ---: | ---: |
| `feedback_cases.json` | 8 | 24 |
| `scenarios.json` | 12 | 36 |
| `tasks.json` | 8 | 28 |

Each set must have complete responses, zero false expansions and at most one miss. In the first set, eight cases require expansion and 24 should leave retrieval unchanged. Let $FP$ count unnecessary expansions and $FN$ count missed expansions. Any missing response fails the check separately. With complete responses the extended suite requires

$$
\begin{aligned}
 \mathrm{FPR}&=\frac{FP}{24}=0,\\[4pt]
 \mathrm{FNR}&=\frac{FN}{8}\le\frac18.
\end{aligned}
$$

These are regression thresholds and give no production error estimate. Expanding on all 32 inputs would detect all omissions but yield a false positive rate of $24/24=1$.

Eight reference cases supply a distinguishing clue and eight lack one. Each decision must be correct. With [background review](./ingestion#review) enabled, the test also checks that the judgment is stored and replay preserves the action already taken.

### Name recognition and identity

**Name recognition** and identity resolution need separate tests. A standalone macOS arm64 CPU trial used `gline-rs 1.1.0`, the INT8 ONNX build of GLiNER multi v2.1 and ONNX Runtime 1.20.1. With the same 15 statements and Chinese category labels for person, project, technology and organization, exact literal matches were $0/27$ at threshold $0.5$. At $0.1$ the model returned 14 candidates, 13 of which matched. For that second run the 27 expected mentions yield

$$
\begin{aligned}
 P&=\frac{13}{14}\approx92.86\%,\\[4pt]
 R&=\frac{13}{27}\approx48.15\%,\\[4pt]
 F_1&=\frac{26}{41}\approx63.41\%.
\end{aligned}
$$

These scores cover literal mentions only. Type accuracy and namesake separation require separate checks. That configuration is absent from the desktop package.
