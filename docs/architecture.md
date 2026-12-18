# How memory works

## Memory, sources and recall

Suppose you tell an agent “Glimpse uses SQLite as its database.” Later you ask how Glimpse stores data.

- **Memory.** The graph connects Glimpse and SQLite through a database relationship. This represents the agent’s understanding.
- **Source.** Open the source to check the original conversation. It may contain a qualification such as “only in tests.”
- **Recall.** Clumsies uses the question, relationships and scope to find applicable memories. A correction can change the answer. Browsing the graph does not reinforce a memory.

## Before and after an answer

1. The host submits a visible message. The resident service deduplicates events and tries to associate feedback with a prior action. A stop request, a precise correction and an execution error have different outcomes.
2. Recall resolves named entities and projects, checks directly applicable instructions and explores terms, evidence links and optional vector matches as needed. Results are rechecked against the live document, scope and permissions.
3. The host receives excerpts and references. When recording is enabled, recall history tracks which versions were offered. The host must report actual adoption separately. A subsequent prompt can express feedback or start another task.
4. Experiences accumulate evidence. The daemon updates the graph and indexes and runs sync and optional extraction in the background. Follow links from a conclusion back to an experience or in the opposite direction.

## Three representations

| Form | Useful for | Limit |
| --- | --- | --- |
| Original | Checking exact words, actions and results | Retention, sync and quotation settings apply. A partial record proves only what was retained |
| Episode summary | Finding a past goal, action, result and feedback | It links back to an available source. Released text cannot be reconstructed from the summary |
| Knowledge | Checking facts about people, projects and technology or applying supported guidance | Conditions, counterexamples and corrections affect eligibility. General principles need independent evidence |

One local HawDB store holds records and graph links. Experiences link to observations, feedback points to evaluated actions and revisions link to supporting, contradictory or qualifying evidence. Indexes can be rebuilt. Cloud PostgreSQL stores accounts, versions, device progress and authorized data. Detailed retrieval timings remain local.

## Projects, relationships and time

A statement binds a relation to participants and conditions. In “Orion uses HawDB to store personal memory”, Orion is the subject, HawDB is the technology and storing personal memory is the purpose. A project can also qualify an instruction. A conversation can take place in Dawn, mention other tools and assign an instruction to Orion. See [Memory across projects](./guides/projects).

A local write or sync updates the document, names, aliases and role links in one HawDB transaction. Recall first matches the current question against the local vocabulary. A verified relationship can lead from a named participant to a project and then to related facts. This bounded second step does not carry instructions between projects. Retrieval checks evidence, version, time, conditions and exceptions before offering a result. It can return no matches.

“Orion uses Tauri” can coexist with “Orion uses HawDB”. A new declaration of Orion's primary database can instead end the previous database relationship. Valid time describes when a fact held. Recorded time describes when it was learned. Importing older evidence does not overrule a newer declaration. The local path uses the event time when available and otherwise the time of receipt. The [command line](./reference/cli) can query both dimensions.

## When recall can expand

The initial allowance is at most 40 ms with a default ceiling of 300 ms. If the user rejects the result of the same task and the reason remains unresolved, a subsequent lookup can expand to 120 ms and then to 300 ms after another rejection. Sufficient evidence ends a search early. A routine follow-up does not raise the allowance. This caps local retrieval work. Generation, synchronization and model startup have their own timing.

With permission, SystemOne can classify feedback and its intensity. When unavailable or uncertain, the service uses conservative local rules and may leave attribution unknown. External extraction proposes inferences. Automatic activation requires support from at least two independent experiences. An explicit user instruction can take effect directly.

## When automatic release is possible

Automatic release requires opt-in. For the same version, form and maximum budget, the past 30 days must include misses at the limit on at least three UTC dates with at least two distinct cues and no successful route. A successful sync within five minutes must also confirm a single device. Active explicit instructions and protected content are excluded. A missing original, disabled recall, model failure or incomplete evidence cannot justify removal. Each form is evaluated independently. Raising the limit cannot restore released content.
