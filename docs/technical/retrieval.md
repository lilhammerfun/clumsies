# Retrieval and ranking

> [!WARNING]
> Experimental build. Do not use. This page is for isolated tests with synthetic data only.

Suppose six statements describe technologies used by Clumsies. Five are recent. A decision from three weeks ago says “Clumsies uses Tauri to reduce long-term maintenance costs.” The first answer omits Tauri. The user says only “You missed the point.” How can the next lookup recover that decision?

## Ceiling, allowance and elapsed time {#budget}

Let $B$ be the owner’s maximum retrieval time in milliseconds, an integer in $[0,60000]$ with default $300$. Setting $B=0$ pauses retrieval. The ordinary allowance is $a=\min(B,40)$. Let $p$ be the previous allowance, defaulting to $a$. Let $w(p)$ be the expanded allowance. The [feedback decision](./ingestion#feedback) determines mode $m$.

$$
w(p)=\min(B,3\max(a,p)).
$$

$$
A(m,p)=
\begin{cases}
0, & m=\mathrm{skip},\\
a, & m=\mathrm{normal},\\
w(p), & m=\mathrm{expand}.
\end{cases}
$$

The $\mathrm{skip}$ branch covers stops, explicit corrections and execution errors. Only a rejection tied to the prior action on an unresolved goal triggers $\mathrm{expand}$. A follow-up question alone does not increase the allowance.

Starting with a normal lookup and fixed $B$, each eligible expansion triples the previous allowance until it reaches the ceiling. After $n$ such expansions,

$$
A_n=\min(B,3^n a),\quad n=0,1,2,\ldots
$$

Given a current allowance $A$ and elapsed time $t$ in milliseconds on a monotonic clock, the remaining time is

$$
L(t)=\max\{0,\min(B,A)-t\}.
$$

For a ceiling of $300$ ms the first expansion gets $120$ ms. If it has sufficient evidence after $17$ ms, it can leave $103$ ms unused. A normal lookup that returns after $43$ ms records `deadline` because it exceeded its $40$ ms allowance. That miss cannot establish [unreachability at the ceiling](./retention#capacity).

| Event | 300 ms ceiling | 80 ms ceiling |
| --- | ---: | ---: |
| Initial question | 40 ms | 40 ms |
| Rejection requiring another search | 120 ms | 80 ms |
| Host retries the same rejection | Reuse prior result | Reuse prior result |
| New answer, rejected again | 300 ms | 80 ms |
| Ordinary new question | 40 ms | 40 ms |

An action triggers at most one increase. Replay rechecks whether the offered versions are still usable. Stops, explicit corrections and execution errors have [separate handling](./ingestion#feedback). Resolving the goal, graph queries, checking originals and reranking share a monotonic clock. Retrieval may finish early. Process startup, observation, external feedback classification, committing the record and generating the answer take additional time.

## From query to results

1. **Recover the goal.** Find the criticized action, previous retrieval and original goal. An expanded query includes the earlier goal and action. “You missed the point” can therefore still lead to technology choices. An unreliable link cannot establish which action was rejected.
2. **Find direct matches.** Check named objects, roles, target IDs and applicable instructions. An indirect question can follow a verified relationship one step further. For example, find the projects someone maintains, then their databases. The second hit cites the first through `via`. A fact from another project grants no authority to apply its instructions.
3. **Check terms and evidence.** Full-text retrieval takes up to 16 items normally or 48 during expansion. Expanded and historical queries also follow evidence links. Direct quotations require permission and retained originals. A summary cannot serve as verbatim text.
4. **Search the index.** With more than 4 ms remaining, try the index and reserve 3 ms for rereading. Text is the default. With local models enabled and at least 12 ms left, FastEmbed can add 384-dimensional `multilingual-e5-small` vectors. The normal limit is 10 candidates and the expanded limit is 28. Expanded HawDB search can use up to eight seeds, three hops and 48 graph context entries.
5. **Check before delivery.** Recheck versions, sources, applicability, exceptions, validity, retention and permissions in the active library. A stale index can suggest a revoked record but cannot reactivate it. The final limit is five hits normally or eight on expansion.

**Why one more step in one place and three hops in another?** A fact chain offered to the agent requires evidence for each step at a common time. The index can look farther for candidates. Reachability alone cannot authorize an instruction.

## Eligibility and ranking

### Resolving conflicting instructions

For an eligible candidate $d$, let $e_d$ indicate an active explicit statement or owner correction and $c_d$ an owner correction. Both take values in $\{0,1\}$. Scope specificity $s_d$ assigns $5,4,3,2,1$ to the current experience, one project, several projects, all projects and unspecified scope respectively.

$$
\pi(d)=10e_d+2s_d+c_d.
$$

This integer compares alternatives for a single exclusive choice outside historical review. The largest possible specificity gain is $8$, below the $10$-point explicitness bonus. Adjacent scopes differ by $2$ and a correction contributes $1$. Conflicting answers tied at the same rank are withheld, independently of lexical similarity.

### Lexical relevance {#relevance}

Let $Q$ and $D$ be the sets of unique terms in the cues and the candidate’s searchable text. `text::terms` applies NFKC and lowercasing, extracts ASCII alphanumeric strings longer than one character and overlapping Chinese bigrams, then filters stop words. For example, 长期维护 produces 长期, 期维 and 维护.

$$
\rho(Q,D)=\begin{cases}
\dfrac{|Q\cap D|}{\sqrt{|Q|\,|D|}}, & |Q|\,|D|>0,\\[6pt]
0, & |Q|\,|D|=0.
\end{cases}
$$

This is the cosine similarity of two binary term vectors. The numerator counts shared terms. The denominator multiplies the vector lengths. Repeating a term adds no weight. With $4$ query terms, $9$ candidate terms and $3$ shared terms, $\rho=3/\sqrt{4\cdot9}=0.5$.

### Candidate score {#score}

In `verify::score`, $k_d$ indicates a `Knowledge` hit, $b_d$ is the source boost, $r_d$ is [remaining strength](./retention#decay) and $q_d$ is [confidence](./graph#confidence). Active explicit instructions and priority items without a structured claim use $r_d=1$ here.

$$
\begin{aligned}
S_0(d)={}&2e_d+0.35k_d+b_d\\
 &{}+1.70\rho(Q,D)\\
 &{}+0.28r_d+0.18q_d .
\end{aligned}
$$

$S_0$ is a ranking score and can exceed $1$. When multiple stages find the same record, the first accepted match determines its boost. Later matches cannot stack more boosts.

| Candidate path | Boost |
| --- | --- |
| Target by record ID | $5$ |
| Previous source requested in historical review | $1$ |
| Cross-scope predicate query without named entities | $0.78$ |
| Explicit rule supplied by the general constraints lookup | $0$ |
| Direct entity match | $0.72+0.12f$ with [node familiarity](./retention#node-strength) $f$, zero when unused |
| One more step from a verified relationship | $0.65$ |
| Full-text result at zero-based position $i$ | $0.45/(1+0.08i)$ |
| Evidence neighbor | $0.38$ |
| Direct hybrid-index hit with raw score $u$ | $0.45\min(1,\max(0,u))$ |
| Neighbor returned by the hybrid index | $0.20$ |

### Ranking after negative feedback {#feedback-ranking}

The adjusted score is $S_1(d)=S_0(d)-P_d$. Set $X_d=1$ for an expanded lookup if the prior lookup offered the same record ID. Set $U_d=1$ if the host also reported using the same reference. Each indicator is zero otherwise.

$$
P_d=
\begin{cases}
1.4,& X_d=1,\ U_d=1,\\
0.8,& X_d=1,\ U_d=0,\\
0,& X_d=0.
\end{cases}
$$

Consider two eligible technology choices. Candidate $d_1$ is the previously omitted Tauri decision. Candidate $d_2$ was used in the prior answer. To isolate the penalty, hold $e=k=q=1$, $b=0.72$ and $\rho=0.5$ fixed. The terms other than strength sum to $4.10$.

$$
\begin{aligned}
S_0(d_1)&=4.10+0.28(0.4)=4.212,\\
S_0(d_2)&=4.10+0.28(0.9)=4.352,\\
S_1(d_1)&=4.212,\\
S_1(d_2)&=4.352-1.4=2.952.
\end{aligned}
$$

Candidate $d_2$ leads by $0.14$ before the penalty, then $d_1$ leads by $1.26$. Had $d_2$ only been offered without reported use, it would score $3.552$. The adjustment leaves stored confidence and strength unchanged. Real expansion also restores the goal and widens the candidate set and output limit. See the [controlled comparison](./evaluation#comparison).

### When can retrieval stop? {#early-exit}

A read stage publishes its verified hits on completion. A later timeout during index search can leave earlier direct matches available. A `deadline` response can therefore contain nonempty `hits`.

**Ordinary requests.** Check after direct matches and check again after lexical search if needed. An expansion skips the first check and tries the lexical and evidence paths unless time expires.

Let $\mathcal K$ contain `Knowledge` candidates satisfying the following requirements.

- At least one condition holds. The record is the requested target, its scope is not marked generic, or its delivered text shares terms with the cues. This test uses delivered text. The [base score](#score) uses searchable text.
- On expansion the previous lookup must also have omitted the record.

The sufficient condition for early exit is

$$
\exists d\in\mathcal K:\quad S_1(d)>2.75.
$$

A score of exactly $2.75$ keeps the search going. Even a top-ranked item from the preceding answer cannot end expansion on its own. Historical queries skip this score test. A final `reason` of `sufficient` can also mean the full search completed with hits. It does not identify a particular exit point.

**Quotation requests.** A verified, quotable original replaces the score test, including for historical requests. `quotes` takes the requested target first, followed by sources in candidate rank order. Each call inspects at most 24 identifiers. Only authorized, verified, previously unseen originals count. Index successful additions within the call from $i=0$.

$$
S_{\rm quote}(i)=12-i,\quad i\in\{0,1\}.
$$

A call adds at most two originals, scoring $12$ and $11$. If the first call found none, a hybrid lookup can supply new sources for another attempt. A summary cannot satisfy the quotation test.

### How much can reranking change? {#rerank}

If retrieval continues, local models are enabled, multiple candidates remain and the remaining time strictly exceeds $45$ ms, `bge-reranker-base` can rerank the top eight. With model logit $z_d$ for $d$,

$$
S_2(d)=S_1(d)+\frac{0.55}{1+\exp(-z_d)}.
$$

For finite $z_d$ the formula implies

$$
0<S_2(d)-S_1(d)<0.55.
$$

At $z_d=0$ the bonus is $0.275$. A missing model score leaves $S_1$ unchanged. Two candidates more than $0.55$ apart cannot swap order through this adjustment alone. The $1.26$ lead of $d_1$ in the example would survive reranking. A normal request has at most $40$ ms, too little for this branch.

Sort by descending score and keep the top five normally or eight on expansion. Then drop `via` hits whose supporting link fell outside the selection. If a second hop ranks fifth and its required first hop ranks sixth, an ordinary lookup returns only four hits. There is no backfill.

## Reading a trace {#trace}

In `clumsies recall --json`, `record` describes retrieval, `hits` carries usable material and `missing` describes gaps. This illustrative excerpt uses milliseconds for allowances and microseconds for stage times.

```json
{
  "response": "expand",
  "allowance": {"budget_ms": 300, "allowance_ms": 120},
  "stages": [
    {"name": "entities", "elapsed_us": 3500, "count": 2},
    {"name": "keywords", "elapsed_us": 9200, "count": 1}
  ],
  "used": null
}
```

Each `stages[].elapsed_us` measures time from the same start. The two observations are 5.7 ms apart. Adding them would double-count time. Stage counts precede final deduplication, conflict checks and delivery limits.

| Symptom | What to inspect |
| --- | --- |
| Empty results | `reason = no_match` means the completed lookup found no eligible hits. `deadline` means the clock ran out, possibly with partial results. `unavailable` means some data could not be read |
| A candidate was never sent | Compare examined IDs in `examined` with delivered references in `offered`. Check conditions, conflicts and space limits |
| An answer ignores a delivered item | `used = null` means no report. `used = []` means the host reported using none. A nonempty list must be a subset of offered references |

The hook allows 5200 characters and 8000 bytes of serialized items including separators. It omits entire items rather than cutting off a trailing exception. If a connecting reference is dropped, dependent `via` hits are dropped too.

See `context.rs`, `selection.rs`, `run.rs`, `verify.rs` and `journal.rs` under `crates/clumsiesd/src/personal/recall`. Index parameters are in `personal/index/engine.rs`. Hook limits are in `crates/bridge/src/hosts/prompt.rs`.
