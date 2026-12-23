# Work tracker

[Work plan](../WORK_PLAN.md) · [Validation criteria](../design/validation.md) · [Playable build](../README.md)

Each task file holds its status, queued work, evidence and verification log. For a change to one task, edit only its file. Update this index when the task list changes.

## Find work

Read **Current priority** in the [work plan](../WORK_PLAN.md), then check the queues for the relevant tasks. Run these commands from the repository root to see the queue and task statuses.

```sh
git grep -E '^- \*\*(Active|Next|Deferred)\*\*' -- 'tracker/*.md'
git grep '^\*\*Status\*\*' -- 'tracker/*.md'
```

Continue the remaining [work plan](../WORK_PLAN.md) in dependency order. Keep [task 23](23.md) running and benchmark hot loops throughout. Favor contiguous batches that can use SIMD. Online play and Vulkan remain outside the initial mission.

## Tasks

### [M0 · Establish a reproducible headless build](../WORK_PLAN.md#m0--establish-a-reproducible-headless-build)

- [00 · Headless builds and the mission runner](00.md)
- [01 · Time, frames and command identity](01.md)
- [02 · World transactions and replay](02.md)
- [03 · Checkpoint restart and recovery](03.md)
- [04 · Desktop host and Metal rendering](04.md)

### [M1 · Prove the two physics foundations](../WORK_PLAN.md#m1--prove-the-two-physics-foundations)

- [10 · Orbital propagation and moving frames](10.md)
- [11 · Swept collisions and fast motion](11.md)
- [12 · Intercept search and warp limits](12.md)
- [13 · Parts, sockets and welds](13.md)
- [14 · Structural loads and failure](14.md)
- [15 · Rotating terrain and ground support](15.md)

### [M2 · Integrate contact, strain and flight](../WORK_PLAN.md#m2--integrate-contact-strain-and-flight)

- [20 · Contact and collision response](20.md)
- [21 · Fracture, staging and fragments](21.md)
- [22 · Forces, fuel and heat](22.md)
- [23 · Mission replay and performance](23.md)

### [M3 · Extend the playable mission to encounters](../WORK_PLAN.md#m3--extend-the-playable-mission-to-encounters)

- [30 · Flight rendering and instruments](30.md)
- [31 · Vehicle assembly and staging tools](31.md)
- [32 · Pilot controls, trajectories and warp](32.md)
- [33 · Live updates, saves and mission recordings](33.md)

### [M4 · Expand the playable physics](../WORK_PLAN.md#m4--expand-the-playable-physics)

- [40 · Joints, wheels and rovers](40.md)
- [41 · Water and shoreline contact](41.md)
- [42 · Aerodynamics and heating](42.md)
- [43 · Pilot programs and control leases](43.md)
- [44 · Tank failures and damage](44.md)

### [M5 · Prove cooperative play and visual quality](../WORK_PLAN.md#m5--prove-cooperative-play-and-visual-quality)

- [50 · Cooperative flight](50.md)
- [51 · Terrain, atmosphere and lighting](51.md)
- [52 · Physics module replacement](52.md)

### [M6 · Meet the full-prototype budget](../WORK_PLAN.md#m6--meet-the-full-prototype-budget)

- [M6 · Full prototype performance budget](M6.md)

## Record progress

Add a `## Queue` section as needed. Start each entry with `- **Active**` for work in progress, `- **Next**` for upcoming work or `- **Deferred**` for postponed work. When a slice is complete, remove its queue entry and any links to it from other queues.

A task is **Open** until there is verified progress. Use **Partial** when a useful subset works and gaps remain. Mark it **Verified** only when the entire exit check passes and the evidence is linked. The MVP can be playable while expanded checks remain open.

Put each check under a descriptive heading in the verification log. Include the command or procedure, what happened and what remains. For shared work, record the details once in the lead task and link to that heading from the other affected tasks. Existing shared entries live under their first listed ID.
