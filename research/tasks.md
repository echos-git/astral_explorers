# Six-worker review plan

**Archived assignment brief.** Both reviews have been delivered. See the [language results](L-INDEX.md), [physics results](P-INDEX.md) and [current work plan](../WORK_PLAN.md). The instructions below describe the original review process.

Read [README](../README.md) first. Use the same **six workers** for both reviews. Each column is independently dispatchable. If only one review is requested, run just that column. Within a review the six workers start in parallel. If fewer slots are available, queue the same assignments in batches and defer peer checks until their inputs exist. W6 also assembles the index after peer checks. There is no seventh research role.

| Worker | [Language and libraries](language.md) | [Physics and other game systems](physics.md) | Reviews the work of |
|---|---|---|---|
| W1 | [L1 · Native Astra projects](language.md#l1) | [P1 · Structural deformation and failure](physics.md#p1) | W6 |
| W2 | [L2 · Candidate discovery and comparison](language.md#l2) | [P2 · Continuous collision, contact and robotics](physics.md#p2) | W1 |
| W3 | [L3 · Numerical performance and parallelism](language.md#l3) | [P3 · Orbits, event time and multiplayer](physics.md#p3) | W2 |
| W4 | [L4 · Dynamic linking and iteration](language.md#l4) | [P4 · Air, heating, land and water](physics.md#p4) | W3 |
| W5 | [L5 · Native graphics and library fit](language.md#l5) | [P5 · Construction, control and energy events](physics.md#p5) | W4 |
| W6 | [L6 · Agent workflow and independent checks](language.md#l6) | [P6 · Throughput, rendering and terrain](physics.md#p6) | W5 |

## Dispatch instructions for a future run

Give each worker the paragraph below, substituting its worker number and **one** packet ID. Each numbered or lettered subtask can be repeated separately. A worker owns one report and one independent check. Use distinct paths so parallel runs cannot overwrite one another.

> Read README.md, research/tasks.md and your linked packet. Take worker Wn and packet ID. Investigate only that packet. Return one section per subtask using research/template.md. Save your report under research/reports/ID.md and your peer notes under research/checks/PEER-ID-by-Wn.md. Do not edit another worker's report. Search beyond the suggested links. Separate source claims, your deductions and any proposed tests. No implementation, dependency changes or performance claims from unrun experiments. Send the owner of an intersecting packet any assumption that affects their result. Identify open questions even if you cannot settle them.

For example, W2 on the language review writes `reports/L2.md` and later checks L1 in `checks/L1-by-W2.md`, relative to `research/`. The future run creates the output directories. The template is deliberately blank.

## Procedure and completion criteria

1. **Set the comparison.** Work from the same design brief. State the population, workload, units, target behavior, correctness constraint and plausible simplest alternative. Fast physics and correct patched conics on unforced coasts are central. Numerical integration during burns is acceptable. Specialization, caching and offload compete with simpler alternatives.
2. **Find and log evidence.** Record query terms, search venues, date, relevant titles, direct links, sections or code locations, versions and why each source was used or rejected. Seek original papers, author notes, implementation documentation, code and developer talks. Record the closest shipped game or simulator. Do not infer the algorithm from a recording. Write down missing evidence instead of treating silence as a negative result.
3. **Compare alternatives.** Apply the same cases to each. Cover worst cases, cost drivers, precision, memory, platform limits, build or bake cost, invalidation and player impact where relevant. Identify the simplest approach that could plausibly work. Give a reason to change the recommendation. Record unsupported comparisons as unknown. Different hardware, tolerances and work counts make raw timings incomparable.
4. **Make the conclusion falsifiable.** Define a future test with inputs, independent expected behavior, success or rejection rule, stress variant and metrics. Explain what a failed test means. Performance proposals should include median and tail cost, work count, allocations and relevant CPU/GPU waits. Separate observed external results from targets and estimates. No benchmark run is part of planning.
5. **Audit.** Follow the last column above. Reopen a decisive source for each subtask, check at least one contrary example per packet, inspect the units and assumptions behind any numbers, and try to reverse the favored conclusion. Mark each subtask supported, disputed or insufficient. Document the exact missing check. The author responds in their own report. Keep unresolved dissent visible.
6. **Synthesize.** W6 produces one index per commissioned review with links to reports, checks, evidence gaps, unresolved conflicts, and prioritized follow-up tests. W1 checks W6's packet and synthesis. Track each item as queued → drafted → checked → reconciled or open. A review is accounted for when all six reports and six checks exist and every open issue has an owner and a next test. Acceptance as evidence does not authorize implementation.

## Cross-checks that matter

| Shared case | Owners | Question to settle together |
|---|---|---|
| A welded stack loses fuel, bends and breaks during impact | P1, P2, P5 | Which state changes, how is impulse counted once, and when does a cut really split a graph? |
| Two vehicles approach during warp, then one burns | P2, P3 | Can a curved encounter be skipped or applied twice? Do rejected candidates leave the coast unchanged? |
| A rover lands at a shoreline and the ground later changes | P2, P4, P6 | Are surface motion, buoyancy, contact, support and terrain versions consistent? |
| A wing deploys behind a booster, then staging exposes it | P1, P4, P5 | Which cached loads are invalid, and how does the new force reach its welds? |
| A GPU task overlaps a terrain-heavy frame | L3, L5, P6 | Do precision and end-to-end latency still meet the workload after synchronization and fallback? |
| A worker changes the layout of a live component | L2, L4, L6 | What enforces ownership, detects a stale layout and permits recovery? |
| A language appears successful in a mixed-model project | L1, L2, L6 | Can the actual native code, model contribution and outcome be attributed independently? |

Cross-review questions may remain open until both reviews run. A later decision document should cite the relevant packet and peer check, including contrary results. Architecture and an implementation schedule follow the reviews.
