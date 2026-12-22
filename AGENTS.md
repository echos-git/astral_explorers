# Klone Space Program

## Understand the plan

1. Start with [README.md](README.md) for the playable mission, build instructions, engineering conventions and longer-term goals.
2. Read [ARCHITECTURE.md](ARCHITECTURE.md) for design decisions and subsystem boundaries. Its opening paragraphs distinguish the current MVP from the expanded prototype.
3. Consult [simulation rules](design/simulation.md) and [positions and precision](design/coordinates.md) when changing physics, trajectories or reference frames.

## Find remaining work

Use [WORK_PLAN.md](WORK_PLAN.md) for priorities, milestone order, task IDs, dependencies and exit checks. Read **Current priority** first. The MVP covers a single craft from assembly through landing on Lune. The M0–M6 backlog also includes later work such as intercraft physics and multiplayer.

Check the [live tracker](TRACKER.md) before starting. Find the relevant work-plan IDs and compare their deliverables and exit checks with the code and [validation criteria](design/validation.md). Mark the slice you take as active. Keep the queue, affected rows and verification log current as you work. Include the tracker update in the same commit as the feature or fix, with a reproducible check, observed result and remaining gaps. Mark a task verified only when its whole exit check passes.

For example, task **32** covers pilot controls, trajectory planning and warp. Check the existing flight and map behavior before choosing which part to implement next.

[research/tasks.md](research/tasks.md) records the original literature review assignments. For the findings behind a decision, use the [physics synthesis](research/P-INDEX.md) or [language synthesis](research/L-INDEX.md).

## Keep commits atomic

Each commit must cover one feature or fix and make sense on its own. Keep it as small as possible while including the code, tests and documentation needed for that change. Keep unrelated cleanup and other features in separate commits. Review the staged diff before committing.
