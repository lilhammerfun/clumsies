# Facts, evidence and time

> [!WARNING]
> Experimental build. Do not use. This page is for isolated tests with synthetic data only.

“Glimpse uses SQLite” and “Only in tests” can arrive in separate messages. One supports a relationship. The other narrows its scope. An audit needs both passages and the effect each had on the assertion.

[![A statement supports the relationship between Glimpse and SQLite. A second statement restricts it to tests](/technical/evidence-en.svg)](/technical/evidence-en.svg)

## What an edge represents

Selecting an edge follows its `memory` ID to the underlying assertion. A relationship with several roles may also appear as a node connecting the participants. Both representations count the evidence once. Independent attribute sources and mention spans below belong to the [identity model](./identity).

| Data | Question | Example |
| --- | --- | --- |
| `Entity` | Which object? | Glimpse or SQLite. Name and kind are metadata |
| `Claim` | Who did what? | `predicate = uses`. Roles in `participants` distinguish the user of a technology from the technology |
| `Meaning` | What does it say and when does it apply? | Test environments only, including any exceptions or one-off limits |
| `Revision` | Which understanding held at which time? | `origin` distinguishes explicit statements, inferences, principles and corrections. `validity` describes status |
| `Evidence` | Which observation in which experience affected this revision? | `supports`, `contradicts` or `qualifies`. The `mentions` array locates participants in the original words |
| `Observation` | What happened? | Host, session, event, actor and time. Original text has its own retention policy |

`Knowledge` holds a current revision and a history. One assertion may have several sources and one observation can support multiple assertions. Two observations in a single experience cannot supply two independent confirmations of an inference.

### Four IDs with different lifetimes

- **Entity ID** identifies a particular Glimpse. It can survive a rename.
- **`Document.id`** identifies the assertion. Another project using SQLite has a different assertion.
- **`Document.version`** guards writes. Submit the version you read so a correction cannot silently replace another device’s change.
- **`Revision.id`** identifies a particular meaning. A historical lookup may select an older revision within one document. Updating a retention setting can leave the meaning intact.

Source events have their own IDs. Preserve each returned `reference` and report it unchanged. Entity IDs and source IDs cannot substitute for it.

## Conditions and authority

Suppose a conversation in Aurora includes “Check interfaces before upgrading Glimpse in production only.” The conversation took place in Aurora, the instruction concerns Glimpse, and the conditions include both production and an upgrade. Looking up that decision from Aurora does not grant authority to apply it there.

`Claim.application` distinguishes named projects, explicitly all projects, unspecified scope and unresolved references. `observed_in` captures where the conversation occurred. Unspecified scope carries no global authority. This excerpt shows the condition fields of `Meaning`.

```json
{
  "conditions": [["production", "prod"], ["upgrade", "upgrading"]],
  "exceptions": ["fresh install"],
  "only_here": false
}
```

Let $q$ be the current goal, $\mathcal G$ the set of condition groups and $E$ the exceptions. The predicate $h(q,s)$ tests for cue $s$ in the goal. `Meaning::applicable` normalizes with NFKC, converts to lowercase, replaces non-alphanumeric characters with spaces and collapses whitespace. ASCII phrases match at word boundaries. Other cues use substring matching.

$$
\begin{aligned}
 C(q)&=\bigwedge_{G\in\mathcal G}\bigvee_{s\in G}h(q,s),\\[2pt]
 X(q)&=\bigvee_{s\in E}h(q,s),\\[2pt]
 A(q)&=C(q)\land\neg X(q).
\end{aligned}
$$

$C$ requires one hit in each group. $X$ detects any exception. With no groups $C$ is true. With no exceptions $X$ is false. “Upgrade prod” passes, “upgrade test” misses a group and “production upgrade for a fresh install” hits the exception. The term `prod` does not match `product`.

$A(q)$ only checks textual conditions. Application also requires an active version, appropriate scope and access. With `only_here`, the current experience must appear in the evidence for this version. A historical lookup can still explain the original decision. See [scope and relationships](../guides/projects).

## Two clocks for a historical answer {#time}

**Valid time** describes when a fact held. **Record time** describes when the library learned about it. Assume a project has a single database for a particular purpose. The owner imports the first and last statements before finding the middle one. Dates below are in UTC.

| Event | Effective | Learned | Statement |
| --- | --- | --- | --- |
| A | Jan 1 | Jan 1 | SQLite |
| C | Jan 20 | Jan 20 | SQLite again |
| B | Jan 10 | Jan 25 | Switch to HawDB |

On Jan 22 a question about Jan 15 can only yield SQLite. By Jan 26 the late event B has split the interval. The same question about Jan 15 now yields HawDB. From Jan 20 onward SQLite is backed by C. Merging the two mentions of SQLite by name would lose the intermediate switch.

### Visibility of one revision {#visibility}

Let $t$ be the requested effective time and $k$ the knowledge cutoff. `Revision::known_by` selects the interval known at that cutoff and removes evidence recorded later. For this interval write $a$ for `valid_at`, $b$ for `invalid_at`, $r$ for `recorded_at` and $e$ for `expired_at`. The last two timestamps specify when the start and end became known.

Use $b=+\infty$ for an open interval. When there is no separate timestamp for learning the end, set $e=-\infty$ so the stored $b$ applies directly. With both query times supplied, `Period::visible` computes

$$
\begin{aligned}
 b_k&=\begin{cases}
 +\infty,&k<e,\\
 b,&k\ge e,
 \end{cases}\\[5pt]
 V(t,k)&=(k\ge r)\land(a\le t<b_k).
\end{aligned}
$$

The first term excludes information learned too late. The second tests a half-open interval. Using January day numbers as shorthand, each letter below precedes the interval covered by that event.

$$
\begin{aligned}
 k=22:\quad &A[1,20),\; C[20,+\infty),\\
 k=26:\quad &A[1,10),\;B[10,20),\\
 &C[20,+\infty).
\end{aligned}
$$

At $t=15$ the two snapshots select A and B respectively. At $t=20$ both select C, including its first instant. Keeping the earlier intervals matters. Applying the latest end everywhere would leak a change imported on Jan 25 into the Jan 22 snapshot. Temporal visibility cannot reactivate a withdrawn instruction.

### Inspect both dates from the CLI

Sign in, grant Codex recall access and use a library containing the relevant events. These commands ask about Jan 15, 2026, with knowledge cutoffs of Jan 22 and Jan 26. Replace project and dates with your own. The commands do not create the example facts.

```sh
printf '%s\n' 'Which database does Glimpse use?' | clumsies recall --json \
  --host codex --session history-review --event jan22 \
  --project Glimpse --as-of 1768435200000 --known-at 1769040000000

printf '%s\n' 'Which database does Glimpse use?' | clumsies recall --json \
  --host codex --session history-review --event jan26 \
  --project Glimpse --as-of 1768435200000 --known-at 1769385600000
```

Compare `period` and `sources` on each hit. With only `--known-at`, the service uses the same point for valid time. `--historical` alone permits old material but skips a second hop without a common snapshot. That avoids joining relationships that never held together. History explains earlier choices without granting authority for a new action.

## Corrections, counterexamples and principles

“Uses Tauri” and “uses Rust” can coexist. Exclusive database choices under the same conditions require time bounds. When incompatible answers have equal support at the same instant, retrieval reports the conflict and withholds both. Arrival order cannot settle it.

### Independent support, confidence and validity {#confidence}

`Revision::evaluate` counts support for one revision at a time. Let $E^+$ contain evidence marked `supports` and $x(u)$ identify the experience behind evidence item $u$. Independent support counts distinct experiences.

$$
n=\left|\{x(u):u\in E^+\}\right|.
$$

Inferences and principles receive the following confidence. Explicit statements and owner corrections receive $1$. Confidence contributes to the [retrieval score](./retrieval#score). It has no calibration as a probability of truth.

$$
q(n)=\min(0.95,\;0.40+0.16n).
$$

| Evidence for a rule about upgrades | Independent support | Confidence | Validity |
| --- | ---: | ---: | --- |
| An interface change forces a rollback | $1$ | $0.56$ | Candidate |
| Another supporting observation in that experience | $1$ | $0.56$ | Candidate |
| A separate upgrade has the same outcome | $2$ | $0.72$ | Active |
| A sandbox upgrade supplies counterevidence | $2$ | $0.72$ | Needs clarification |

An ordinary statement, inference or principle enters `needs_clarification` if it has counterevidence, no support or an unresolved project reference. Otherwise an explicit statement is active immediately. An inference or principle requires $n\ge2$. Confidence saturates at $n=4$. Counterevidence can still change validity.

When the owner narrows the rule to checking compatibility before production upgrades, the correction creates a revision with independent authority. Losing previous support cannot undo the correction. Reevaluation leaves revoked revisions withdrawn.

See `crates/memory/src/world.rs`, `knowledge.rs` and `crates/clumsiesd/src/personal/world/temporal.rs`. The [evaluation](./evaluation) includes all six import orders of three dated statements.
