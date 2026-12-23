# Cooperative flight

[Plan 50](../WORK_PLAN.md#m5--prove-cooperative-play-and-visual-quality) · [T10](validation.md#t10--cooperative-play) · [Flight solver](simulation.md#piloted-formations)

## The host boundary

The [session](../src/multiplayer.rs) owns one [formation](../src/fleet.rs). A station holds an assignment to a ship, the pilot’s held input, selected target and lease term. A new design creates a ship once. Neither a disconnect nor a cut removes its slot. Future launch sites can change initial conditions without changing control messages. A future handover needs a new term, neutral controls and a fresh assignment. Docking still needs its own contact-time transaction.

The transport identifies the station. An order supplies the last displayed host tick, lease, assembly revision, vote round and a strictly increasing sequence. The writer accepts edges at its next uncommitted control boundary. It rejects future stamps, stamps more than 120 control ticks old, old terms, retries and actuation for an obsolete assembly. Neutral stick releases and the collective brake remain useful through a cut. The continuous rover setpoint queue cannot stand in for discrete launch and staging edges.

A departing pilot loses steering, throttle, RCS and automatic guidance. The ship coasts or falls, and released hardware retains its actual settings. A returning pilot gets a fresh lease. Camera motion, presentation settings and maneuver previews stay local. The chosen maneuver direction is a control input to that ship alone.

## Consent

- A request names a physics or time warp rate, or an absolute maneuver epoch. The proposer votes once. The host has one vote like every other pilot.
- Period and Option-period acknowledge the displayed request regardless of its mode. A click on the same rate works too. Votes are idempotent within a round. A stale increase cannot approve a different proposal. At 1×, comma dismisses a proposal. At higher rates it also steps down immediately.
- A change in membership cancels consent and returns to 1×. A contact, safety stop or expired node discards pending consent. A disconnect never supplies the last vote.
- The chosen rate is a ceiling. Apply the most restrictive physical limit across the formation. A node request cuts only the proposing ship’s engines and disarms its jets after consent. Stop every ship at the same epoch. Any pilot may cancel or resume at 1×.
