# Session events and feedback

> [!WARNING]
> Experimental build. Do not use. This page is for isolated tests with synthetic data only.

“Still wrong” carries almost no search terms. To decide what to retrieve, Clumsies needs the action being criticized, its original goal and what it already offered. A complaint about an external service calls for a different response.

## From events to observations

A session log belongs to the host. Hooks deliver visible events as they happen. JSONL import reads a file the owner selects. Both paths normalize input to `ObservationInput`. An observation captures one actor’s contribution. An experience connects a goal, actions, outcomes and feedback. One session can contain several experiences.

| Event | Local behavior |
| --- | --- |
| `SessionStart` | Clear the session’s context reuse record. Keep the library intact |
| `UserPromptSubmit` | Read the prompt, identify the action it may address, then record and retrieve as permitted |
| `PostToolUse` | Record tool name and recognized status. Link the result to the action with `response_to`. Skip Clumsies’ own MCP calls |
| `Stop` | Record the visible final answer if the host supplied one |
| `Interrupt` | Record an interrupted outcome on hosts that emit this event |

Live tool calls, replies and interrupts can only extend a recorded prompt. Clumsies matches the host, session and turn. If the host omits the turn identifier, it uses the most recent prompt in that host session. It skips events with no matching prompt.

Older versions and manual imports can leave partial conversations containing only tool calls or replies. Summaries without a user prompt are excluded from routine recall. They remain available for inspection and historical queries.

Tool arguments, terminal output and hidden reasoning are excluded from tool events. Visible user messages and replies can still contain that material. [Connection settings](../guides/agent-runtime) control recording, recall, retention, feedback analysis and knowledge extraction separately. Importing a log grants no runtime access to that host.

### Recognizing retries

Source identity combines `host`, `session` and `event`. These two source keys come from the same turn.

```json
[
  {"host":"codex","session":"s7","event":"prompt:t9"},
  {"host":"codex","session":"s7","event":"reply:t9"}
]
```

The role prefix distinguishes the question from its answer. Replaying `prompt:t9` adds no new observation. Repeating the same words in an independent experience can provide new support.

The hook tries `turn_id`, `prompt_id`, `message_id` and `uuid` in order. Tool events prefer `tool_use_id`. Without a stable identifier the hook generates one, which limits deduplication across deliveries. Custom integrations should persist and resend upstream IDs on retries. Deduplicating by text would discard genuine repetition.

## How feedback changes the next action {#feedback}

A reply can contain several judgments. Each fragment points into the original message by Unicode scalar offsets. It records `action`, `target`, `assessment`, `emotion`, `intensity` and `judge`. Offsets avoid a second copy of the quotation.

The table follows decision priority. An earlier matching branch takes precedence in a mixed reply.

| Reply | Assessment | Response |
| --- | --- | --- |
| “Stop here.” | `stop` | Pass on the stop instruction |
| “Use it only in tests.” | `correction` | Apply the explicit correction and identify affected assertions |
| “The command timed out.” | `execution_error` | Address the execution failure |
| “You still missed a requirement.” | `rejected` | Search the original goal again if this refers to the preceding answer, approach or result |
| “That service is down again. How annoying.” | External event | Record its impact if appropriate. This alone says nothing about the agent’s work |
| “Yes. Now check another project.” | Acceptance and a new goal | Use the ordinary allowance for the new goal |

The first three branches skip retrieval. The fourth can [raise the allowance](./retrieval#budget). Strong emotion may change [strength](./retention). A rejection alone does not identify a false fact or prove that any particular item was used.

### SystemOne and uncertainty

Local rules handle clear stop instructions, corrections and execution errors directly. With SystemOne configured and recording, original retention and feedback analysis permitted, the service can send the goal, prior action, known outcome and current passage for a quick judgment.

**Classification.** Separate `Choice` questions identify the target, assessment and emotion. For $K$ options, the provider returns its selection $c$ and the full distribution $(p_1,\ldots,p_K)$. Option IDs must match the request, and the probabilities must satisfy

$$
0\le p_i\le1,\quad
\left|\sum_{i=1}^K p_i-1\right|\le 10^{-3}.
$$

An invalid distribution rejects the response. Given a threshold $\tau$, the service checks the probability $p_c$ of the selected option. The symbol $\bot$ denotes an unknown result. An explicit `unknown` selection stays unknown.

$$
\widehat y=
\begin{cases}
c,&p_c>\tau,\\
\bot,&p_c\le\tau .
\end{cases}
$$

Target and assessment use $\tau=0.5$. With probabilities $0.45$, $0.35$ and $0.20$, even the largest share falls below the threshold. A tie at exactly one half also fails.

Emotion requires a higher threshold of $\tau=0.75$. Unresolved targets also have an [action attribution rule](#decision).

**Magnitude.** `Score` accepts a value $x$ from $0$ to $K-1$ on a scale with $K$ levels and converts it to an integer on a 100-point scale.

$$
S(x,K)=\operatorname{round}\!\left(\frac{100x}{K-1}\right).
$$

A five-level scale gives $S(3,5)=75$. An unknown emotion has intensity zero. Consequence requires an outcome. Surprise also requires a prior expectation. Each uses the maximum available score across fragments and stays missing without observations. See [salience normalization](./retention#signals).

**Deadline.** The service processes at most the first four fragments sequentially. For a maximum retrieval budget $B$ in milliseconds, all fragments share a single deadline with integer division rounded down.

$$
T(B)=\min\!\left(100,\left\lfloor\frac{B}{4}\right\rfloor\right).
$$

The default gives $T(300)=75$ ms. If $B<4$, then $T(B)=0$ and external judgment is skipped. The service releases the storage lock during the call and rechecks permissions and the action version on return. A timeout or invalid response still allows local processing. [Retrieval](./retrieval#budget) starts its own clock.

### Why a successful response can leave retrieval unchanged {#decision}

Consider “You left out cost again.” Suppose `assessment` selects `rejected` with probability $0.94$ and `target` selects `answer` with probability $0.48$. The answer score alone does not establish the target. Whether the feedback concerns the previous action depends on the remaining probabilities. Local rules can still recognize an explicit omission independently.

**Action attribution.** When a specific target is unresolved, the service pools three mutually exclusive alternatives covering the answer, approach and result. An explicit external target remains external.

$$
\begin{aligned}
p_{\rm act}={}&p_{\rm answer}+p_{\rm approach}\\
 &{}+p_{\rm result}.
\end{aligned}
$$

At $p_{\rm act}\ge0.80$, `action` identifies the preceding action while leaving its precise aspect unspecified. The following examples hold rejection probability at $0.98$. The three entries correspond to answer, approach and result. The remaining mass belongs to external and unknown. Assume a known preceding action and no higher-priority feedback.

| Three target probabilities | Action mass | Emotion decision | Effect of this judgment |
| --- | ---: | --- | --- |
| $0.40,0.25,0.24$ | $0.89$ | Anger at $0.75$ stays unknown | Rejection applies to the preceding action and can trigger expansion |
| $0.40,0.21,0.18$ | $0.79$ | Anger at $0.80$ is accepted | Target unknown, insufficient grounds for expansion |

These are inputs from `pooled_attribution_requires_strong_evidence_and_does_not_guess_emotion`. The first case can recover a missed fact without identifying an emotion. In the second case, anger alone does not warrant a wider search.

The endpoint receives an HTTP POST. The request has a JSON-encoded string in `state` and a map keyed by question name in `questions`. Each fragment can travel with the goal, prior action, outcome, expectation, reply and fragment. Their respective limits are 160, 360, 240, 160, 480 and 240 Unicode scalar values. When auditing disclosure, include both the reply excerpt and the individual fragment.

| Check | Requirement |
| --- | --- |
| Response shape | `answers` must match each requested question and its `choice` or `score` type. The response body is limited to 128 KiB |
| Option IDs | `probabilities` must cover every key in `criteria` and `choice` must be one of the named options |
| Scale | The indices and labels in `legend` must match the question. The probability map must include every level |
| Timing | An individual request has a 120 ms limit. Live classification also has a shorter deadline shared across fragments. With the default budget a correct 90 ms response misses the 75 ms deadline |

### Combining local and model judgments {#review}

Local rules and the model can split a reply differently. Two half-open spans $[a,b)$ and $[c,d)$ overlap when

$$
\max(a,c)<\min(b,d).
$$

Adjacent spans are disjoint. `apply_feedback` keeps the local assessment when a prediction is unknown. If a model combines two clauses and contradicts a definite local assessment in either overlapping span, that local judgment stands.

**Background review.** `CLUMSIES_SYSTEMONE_MODE` defaults to `inline` with the foreground deadline above. In `background` mode, local rules drive the current decision. The service queues a review after committing the observation. Each open library can queue 16 jobs. A full queue leaves the local judgment in place. Queue entries contain identifiers, versions and the access source. Background requests have a 45-second limit per request and 60 seconds for the whole judgment, separate from retrieval.

The service checks permissions, versions and originals before and after review. Removing the original or withdrawing permission prevents a stale write. A review can update feedback and analysis priority while preserving the retrieval decision already applied. Replaying the event cannot trigger another expansion.

Set `CLUMSIES_SYSTEMONE_MODEL` to include `model` in each request. Changing the model requires renewed feedback analysis consent. See the [integration guide](../guides/agent-runtime) for configuration. See the [synthetic feedback evaluation](./evaluation#systemone) for model quality and latency.

## Extracting facts

Feedback and extraction have separate grants. `check_model` runs entity and relationship extraction on a fictional message and verifies the participants, direction and predicate. It issues a single-use ticket bound to the login, settings version, endpoint and model. The ticket expires after five minutes. No sample is stored. Only `connect_model` can accept a ticket and enable extraction.

Only new host messages enter the queue by default. Opting into history covers complete user messages in the reviewed set whose original records still exist and whose versions match. Later backfills use `preview_history` and `process_history` to check the scope. Model requests run without a storage lock. The worker verifies settings and evidence versions again before requesting relationships and before committing results.

Local rules can recognize directly stated facts and instructions. The graph extractor reuses the `extract_nodes` and `extract_edges` prompt templates from `chronicle-core`. It identifies entities in the user’s words, then proposes directed relationships among candidates. The service checks material IDs, subjects, literal values and conditions before accepting a proposal.

Consider the test input “Glimpse 只在测试环境使用 SQLite。” (Glimpse uses SQLite only in tests). The second request might return this candidate edge.

```json
{
  "source_entity_name": "Glimpse",
  "relation_type": "USES",
  "target_entity_name": "SQLite",
  "fact": "Glimpse 使用 SQLite",
  "episode_indices": [0]
}
```

1. **Check the source.** Index 0 identifies the current user message. Each name must identify a unique candidate, the two objects must differ, and both names must occur in the same affirmative assertion. “Glimpse uses Tauri, Atlas uses SQLite” cannot support the proposed edge.
2. **Preserve conditions.** The predicate becomes `uses` with `subject` and `object` roles. The service recovers `conditions = [["测试环境"]]` from the original wording. A production query cannot rely on this claim.
3. **Handle attributes separately.** For a statement that Tauri uses the MIT license, `has_property` needs one subject. Changing the value to GPL or borrowing an attribute name from another message loses literal support. Each attribute and edge has its own [evidence](./graph).

The first response permits up to 24 entities, eight attributes and three proposals such as preferences. A relationship response permits up to 16 edges. Exceeding any limit invalidates that batch. Within the limits, a candidate lacking support can be skipped while others proceed. These checks cannot guarantee a correct predicate. [Compare against labeled examples](./evaluation) to measure that separately.

## What integrations should preserve

- `prompt` combines observation and recall. With recall alone, results can be returned in memory without persisting a new observation, request fingerprint or delivery record. With recording alone the host gets no memory context.
- MCP clients can separate `memory_observe` from `memory_recall`. `memory_adopt` accepts references offered by that lookup. `memory_learn` submits a sourced inference with no authority to declare it an explicit user instruction.
- The hook places `recall`, `items` and `missing` inside `additionalContext`. In the same session, `reuse: true` can stand in for a previously delivered version. Ignore a bare reference if the prior text is unavailable. The host can continue answering when the hook fails.

See `crates/bridge/src/hosts/events.rs`, `crates/cli/src/hook.rs` and `crates/memory/src/feedback.rs`. The optional classifiers and extractors live in `crates/clumsiesd/src/personal/analysis/system_one.rs` and `extractor.rs`.
