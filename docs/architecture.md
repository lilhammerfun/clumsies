# How memory works

> [!WARNING]
> Experimental build. Do not use. This page is for isolated tests with synthetic data only.

You tell an agent that Glimpse uses SQLite only in tests. Days later it suggests SQLite for production. Start with that relationship to find out what happened.

## Memory, sources and recall

Search for Glimpse in the memory space. Open its relationship with SQLite. If “only in tests” is missing, expand the source and [correct the conditions](./guides/memory) after checking the original.

If the condition is intact, open the conversation in which the problem occurred and check the retrieval record. It identifies the versions offered at that time. Actual use depends on what the host reports. See [system architecture](./technical/) for the technical details.

## Before and after an answer

Before an answer, Clumsies searches for memories that apply to the task. Afterward the host can record the visible answer and tool status. The next message may evaluate that answer or start a new task. These events affect different parts of memory.

| Mechanism | Effect on the graph and retrieval |
| --- | --- |
| Observation | Identify objects, properties and relationships in permitted events |
| Surprise | A difference between a prior expectation and an outcome can make the experience more memorable |
| Repetition | Independent experiences can reinforce the same assertion. Reopening details adds no support |
| Negative feedback | A rejection of the last answer can broaden the search for an unresolved task |
| Correction | Revise the statement or its scope while retaining prior evidence for review |
| Association | Follow verified links, for example from a maintainer to a project’s database |
| Generalization | Independent experiences can support a broader principle. A counterexample can suspend its use |
| Forgetting | Memories can become harder to retrieve over time. Originals, summaries and assertions have separate retention decisions |
| Retrieval budget | Bound search time and help assess whether a particular form of memory remains accessible |

## Three representations

**Original messages** let you check the exact words. A retained fragment supports only the passage it contains.

**Episode summaries** capture goals, actions, results and feedback. References can lead back to surviving originals. A summary cannot reconstruct deleted words.

**Semantic memory** represents the agent’s understanding of facts, preferences or principles. It can outlast the conversation and change with new evidence or corrections. See [storage and sync](./technical/storage).

## Projects, relationships and time

One personal library can contain many projects. A conversation in Aurora about Glimpse’s test database has no authority to change Aurora’s database. See [scope and relationships](./guides/projects).

A later database change can have its own effective date. When importing an older record, distinguish when the change occurred from when the library learned about it. See [historical queries](./technical/graph#time).

## When recall can expand

The default ceiling is 300 ms. An ordinary question starts with up to 40 ms. If the user points out an omission, Clumsies can expand the allowance to 120 ms. A rejection of the next answer can raise it to 300 ms. Retrieval ends early when the evidence is sufficient. Ordinary follow-ups leave the initial allowance unchanged.

[Feedback classification](./technical/ingestion#feedback) distinguishes rejection, explicit correction and external failure. [Retrieval and ranking](./technical/retrieval) explains how an expanded search can find overlooked material.

## When automatic release is possible

Automatic cleanup defaults to off. An ordinary miss cannot trigger deletion. Once cleanup is enabled, several dates and cues must establish that the same form of memory is unreachable at the maximum budget, with no successful path. Active explicit instructions and protected items remain. See [memory controls](./guides/memory) and [strength and forgetting](./technical/retention).
