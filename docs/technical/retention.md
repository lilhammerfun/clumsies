<script setup>
import RetentionCurve from "../.vitepress/theme/RetentionCurve.vue"
</script>

# Strength and forgetting

> [!WARNING]
> Experimental build. Do not use. This page is for isolated tests with synthetic data only.

An instruction can remain valid after months of disuse. A surprising event can produce a mistaken belief. Clumsies separates ease of recall, current applicability and access to the original words.

## Which experiences stand out? {#signals}

`Significance` uses only observed signals, each on a 0–100 scale. The weights tune memory behavior. They tell us neither the user’s personality nor whether a statement is true.

| Signal | Weight | Required evidence |
| --- | ---: | --- |
| Emotional intensity | 0.15 | An attributable emotion and degree |
| Surprise | 0.20 | A prior expectation and an observed outcome |
| Consequence | 0.25 | An actual outcome |
| Explicit feedback | 0.15 | An identifiable action being evaluated |
| Independent repetition | 0.25 | Support from a separate experience |

Let $I$ be the set of observed signal indices, $x_i$ the measured values and $w_i$ the weights above. The normalized weighted mean $v$ lies in $[0,1]$ when any signal is available. The symbol $\bot$ denotes a missing observation.

$$
v(I)=
\begin{cases}
\dfrac{\sum_{i\in I}w_i x_i}{100\sum_{i\in I}w_i}, & I\ne\varnothing,\\[6pt]
\bot, & I=\varnothing .
\end{cases}
$$

Suppose emotional intensity is $80$ and explicit feedback is $20$. When the consequence is unknown, only these two signals contribute. If the consequence is known to be zero, its weight still enters the denominator.

$$
\begin{aligned}
v_{\rm missing}
&=\frac{0.15(80)+0.15(20)}{100(0.15+0.15)}\\
&=\frac{15}{30}=0.50,\\[4pt]
v_{\rm zero}
&=\frac{15+0.25(0)}{30+100(0.25)}\\
&=\frac{15}{55}\approx0.273 .
\end{aligned}
$$

The first case lacks evidence about the outcome. The second has evidence of low impact. They yield different initial strengths and half-lives.

## Decay and reinforcement

### State and initialization

After reinforcement $j$, the state is $(s_j,h_j,t_j)$. Here $s_j$ is strength immediately after the update, $h_j$ is the half-life in days and $t_j$ is the timestamp in milliseconds. Index $j=0$ denotes the first observation.

Let $v_0$ be initial salience. Initialization substitutes $0.25$ only when $v_0=\bot$.

$$
\begin{aligned}
s_0 &= 0.35 + 0.65v_0,\\
h_0 &= 2 + 12v_0 .
\end{aligned}
$$

Since $0\le v_0\le1$, initial strength lies in $[0.35,1]$ and the initial half-life in $[2,14]$ days. With all signals missing, $s_0=0.5125$ and $h_0=5$ days. With measured zeros, the values are $0.35$ and $2$ days.

### Time decay {#decay}

At time $t$, convert the elapsed milliseconds to days $d(t)$ and calculate the remaining strength $R_j(t)$.

$$
\begin{aligned}
d(t)&=\frac{\max(0,t-t_j)}{86\,400\,000},\\
R_j(t)&=s_j\,2^{-d(t)/h_j}.
\end{aligned}
$$

One half-life halves the remaining strength. A timestamp earlier than $t_j$ gives zero elapsed time to avoid amplification. To reconstruct a past state, also select the revision using [valid and recorded time](./graph#time).

### Independent evidence

Repeated mentions within one experience count once. The reconstruction keeps the earliest timestamp and the highest-scoring signal set for that experience. It processes experiences in event order. Starting with the second independent experience, it sets the repetition signal to $100$ before combining it with other observed signals. Searching or opening details never reinforces a memory.

Let $v$ be the salience of the new evidence. The reinforcement function falls back to $0.5$ if the score is missing. Set $d=d(t)$ and $r=R_j(t)$. The spacing factor $k$ controls how fast the half-life grows.

$$
k(d)=
\begin{cases}
1, & 0\le d\le 7,\\
\tfrac12, & d>7 .
\end{cases}
$$

Let $g$ be the growth factor. Reinforcement adds to the decayed strength. Strength is capped at $1$ and the half-life at $3650$ days.

$$
\begin{aligned}
g &= 1+k(d)(0.5+v),\\
h_{j+1} &= \min(3650,h_jg),\\
s_{j+1} &= \min(1,r+0.25+0.4v),\\
t_{j+1} &= \max(t_j,t).
\end{aligned}
$$

### Worked example for days seven and eight {#worked-example}

Using the case with missing consequence, $v_0=0.5$ gives $s_0=0.675$ and $h_0=8$ days. On day eight, an independent observation supplies only a full repetition signal, so $v=1$.

$$
\begin{aligned}
r&=0.675\cdot 2^{-8/8}=0.3375,\\
s_1&=\min(1,0.3375+0.65)\\
   &=0.9875,\\
h_1&=8\,(1+0.5\cdot1.5)=14.
\end{aligned}
$$

Move that observation back one day. With $k(7)=1$, the new half-life is $20$ days and strength reaches its cap of $1$. The jump comes from the piecewise spacing factor. Move the slider between days seven and eight to check both results.

<RetentionCurve />

## Familiarity with a node and its relationships {#node-strength}

Node statistics distinguish discussing Glimpse from confirming that Glimpse uses SQLite. Repeatedly discussing its UI adds no support to the database relationship.

- **Nodes** aggregate locally verifiable mentions and sources of active assertions. A working directory alone does not count. **Relationships** use supporting observations for the specific revision.
- A single experience contributes one reinforcement using its earliest time and highest visible signal. Late imports are ordered by event time and removed sources trigger a review of the remaining evidence.
- The last delivery to an agent has a separate timestamp. Inspecting details, reviewing history and replaying events add no independent support.
- When an ordinary query explicitly mentions multiple objects, ranking can estimate familiarity from the latest 64 observations, adding at most $0.12\,R_{\rm node}(t)$. Details can use the full history. This bonus has no role in historical review, validity or deletion.

## What survives compression?

| Operation | Retained information | Can the original words be recovered? |
| --- | --- | --- |
| Lossless compression | Serialized bytes of the same record | Yes, by decompressing and checking the digest |
| Episode summary | Goal, action, result, feedback and source references | Follow the references if the originals are retained and accessible |
| Generalization | A rule supported by multiple experiences, conditions and counterexamples | Check each surviving source. A principle cannot reproduce the conversations |
| Release originals | Summaries, relationships and principles may remain | A summary cannot reconstruct deleted verbatim text |

These forms can coexist. A summary may still contain short phrases after the original is removed. To remove derived assertions as well, review the evidence and consider [deleting the experience](../guides/memory).

## How the time ceiling limits capacity

The amount retrievable in 300 ms depends on the device, cues, decoding cost and evidence paths. Clumsies evaluates originals, summaries and knowledge independently against the **maximum budget**. Ending a regular search after 40 ms cannot establish that a memory is unreachable in 300 ms.

1. **Check measurement conditions.** Automatic cleanup defaults to off. When enabled, it considers records last changed more than a day ago. Recording, recall and sync must all be enabled. The server must report one device, a successful sync within five minutes and no sync error. Other devices keep their retrieval traces private.
2. **Measure access paths.** Establish the target, version and usable cues. Check direct references, terms and evidence paths, including reading, decoding and verification. Any timely path yields `found`. Only complete measurements where all viable paths miss the ceiling can yield `unreachable`. An unready index, missing target, fault, zero budget or early exit is inconclusive or skipped.

### Evidence required for release {#capacity}

Fix the device, object, revision, representation and budget $B$. Over the last 30 days, let $D$ be the set of UTC dates with confirmed failures, $C$ the distinct cues among those failures and $H$ the number of successful samples. In a confirmed single-device library, an unprotected item needs the following evidence for release review.

$$
\begin{aligned}
E={}&(B>0)\land(H=0)\\
 &{}\land (|D|\ge 3)\land(|C|\ge 2).
\end{aligned}
$$

A regular hit can increase $H$. A regular miss or an inconclusive measurement cannot add a failure date. Repeated failures for a representation on the same day yield one stored failure. A change to revision, representation or budget excludes earlier samples from the decision.

When $E$ holds, maintenance still checks that the latest probe failed and rechecks sync status, dependencies and protection rules. Active explicit instructions and critical exceptions have safeguards. Outstanding assertions or unresolved original availability can prevent removing a whole experience.

Suppose one cue fails on Monday and Tuesday, and another fails on Wednesday. If a direct reference succeeded for that same original on Tuesday, it stays. A Wednesday measurement of the summary would not count as a third day for the original either. [Manual checks](../reference/cli) with `clumsies assess` never delete a memory because the check failed.

See `crates/memory/src/retention.rs` and `salience.rs`. Under `crates/clumsiesd/src/personal/recall/capacity`, `measure.rs` measures paths, `sweep.rs` selects records and `mod.rs` checks evidence and release conditions.
