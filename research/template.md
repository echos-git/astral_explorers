# [Packet ID] · [Question]

Use this form for a future review. Replace brackets, keep packet and subtask IDs stable, and mark unavailable evidence explicitly.

| Field | Entry |
|---|---|
| Worker, date, reviewer | [Wn, date, Wm] |
| Subtasks and status | [IDs and status for each] |
| Decision this informs | [What could change?] |
| In scope and excluded | [Boundaries, platform, version and reason] |
| Shared assumptions | [Units, workloads and other packet IDs] |

## Search log

| Venue, query and access date | Sources screened | Included or excluded and why | Gaps or stopping point |
|---|---|---|---|
| [entry] | [titles] | [reason] | [gap] |

## [Subtask ID] · [Specific question]

Repeat this section per subtask.

| Claim ID | Direct source and pinpoint | What it establishes | Evidence type and limits |
|---|---|---|---|
| [ID.1] | [author, title, date, URL, section or commit and line] | [claim] | [published result, inspected implementation, creator report, observation or inference] |

| Alternative | Expected behavior | Cost drivers and failure cases | Evidence IDs and uncertainty |
|---|---|---|---|
| [simplest baseline] | [behavior] | [cost] | [IDs] |
| [alternative] | [behavior] | [cost] | [IDs] |

**Counterexample.** [Strongest contrary evidence and whether it changes the recommendation.]

**Future test.** [Inputs and units, initial state, event sequence, independent reference, metric, proposed tolerance or rejection rule, stress variant, hardware and build assumptions. Label any already published measurements and their source separately.]

**Conclusion.** [Conditional recommendation, confidence and what would reverse it. Record unknowns without guessing.]

## Handoffs

| Packet receiving the finding | Assumption or conflict | Owner and next check |
|---|---|---|
| [ID] | [issue] | [owner] |

## Peer check in a separate file

| Subtask and claim | Source reopened or calculation repeated | Counterexample or concern | Verdict and requested correction |
|---|---|---|---|
| [ID] | [pinpoint or inputs] | [finding] | [supported, disputed or insufficient] |

Author response goes in the original report. Link the check, state what changed and retain unresolved dissent.
