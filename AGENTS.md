# Klone Space Program

## Understand the plan

1. Start with [README.md](README.md) for the playable mission, build instructions, engineering conventions and longer-term goals.
2. Read [ARCHITECTURE.md](ARCHITECTURE.md) for design decisions and subsystem boundaries. Its opening paragraphs distinguish the current MVP from the expanded prototype.
3. Consult [simulation rules](design/simulation.md) and [positions and precision](design/coordinates.md) when changing physics, trajectories or reference frames.

## Find remaining work

Use [WORK_PLAN.md](WORK_PLAN.md) for priorities, milestone order, task IDs, dependencies and exit checks. Read **Current priority** first. The MVP covers a single craft from assembly through landing on Lune. The M0–M6 backlog also includes later work such as intercraft physics and multiplayer.

The work plan has no live completion checklist. For the requested feature, find the relevant task and compare its deliverable and exit check with the implementation in `src/` and `native/`. Look up the corresponding T01–T10 or T01a checks in [design/validation.md](design/validation.md). A feature may already be playable while some of its expanded-prototype checks remain open.

For example, task **32** covers pilot controls, trajectory planning and warp. Check the existing flight and map behavior before choosing which part to implement next.

[research/tasks.md](research/tasks.md) records the original literature review assignments. For the findings behind a decision, use the [physics synthesis](research/P-INDEX.md) or [language synthesis](research/L-INDEX.md).

## Keep commits atomic

Each commit must cover one feature or fix and make sense on its own. Keep it as small as possible while including the code, tests and documentation needed for that change. Keep unrelated cleanup and other features in separate commits. Review the staged diff before committing.
