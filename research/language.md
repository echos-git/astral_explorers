# Planned review · Native language and library choices

**Archived assignment brief.** [Completed review](L-INDEX.md) · [Six-worker roster and audit procedure](tasks.md) · [Report template](template.md) · [Design brief](../README.md)

The future review should support an actual language decision for a performance-sensitive game made mostly by Astra and Sol. Keep the initial language pool open. C, Zig, Odin and Rust are examples from the project owner. C++, other systems languages and narrowly scoped mixed-language designs are eligible under the same criteria. The tools installed on one machine carry no selection weight.

Start all six packets together. Before reading one another's rankings, record initial criteria and plausible disqualifiers. W2 circulates a candidate list early. Other workers can begin with the common workloads and apply them to any new serious candidate before sign-off. Suggested sources below are leads from preliminary scouting. Recheck dates, versions, attribution and scope.

## Common comparison cases

These are specifications for comparing evidence and designing future experiments. No code or timing runs are requested in this review.

| Case | Ask the same question of each finalist |
|---|---|
| A · Precision | Can a double-precision coast evaluator handle many independent epochs without state drift? How would the language isolate strict numerical code from relaxed math in unrelated kernels? |
| B · Hot loop | Compare a scalar reference and a batched swept-bounds pass over identical inputs. Address SIMD layout, thread ownership, scratch allocation, ordered output and recovery from overflow. |
| C · Changing topology | A second agent adds a damage field, a third changes the weld graph, and a fourth repairs a stale cache after a split. Which errors are caught before runtime? How are failures reproduced? |
| D · Iteration | Replace a running force calculation, reject an incompatible state layout, then rebuild the same logic into an optimized release. Price compile, link, pause, per-call and lost optimization costs separately. |
| E · Graphics | Trace one draw and one compute job through native Metal and Vulkan. Include data layout, shader generation, validation, GPU capture and headless testability. |

## L1

**W1 · What have people actually built with GPT‑6.3 Astra?**

- **L1a · Discover cases.** Search public repositories and release notes, developer posts, native game showcases and technical retrospectives for exact and variant model names plus language, platform and graphics terms. Search failures and abandoned ports too. Start with native games, then graphics tools, simulators and other substantial native applications. Search beyond English when useful. Deduplicate reposts by project.
- **L1b · Verify attribution.** Identify OS, runtime language versus build tools, engine, graphics API, source availability, release or build artifact, explicit model credit, task performed by the model, human edits and use of other models. Distinguish a native renderer from a webpage with a native preprocessing tool. Track Sol separately where evidence exists. Do not substitute a different model generation without labeling it.
- **L1c · Assess success.** Separate a visual demonstration, reproducible build, working feature, maintained release and measured result. Record unsuccessful iterations and constraints, including missing tests. Look for independent reproduction. A collection of successful posts has no denominator for a success rate.

**Leads to verify.** The [cross-scale Windows project](https://www.reddit.com/r/codex/comments/1ypaf11/i_used_gpt63_astra_in_codex_persistent_mode_to/) raises mixed-language and mixed-agent attribution. [RustCraft's development account](https://www.reddit.com/r/codex/comments/1yl1j1y/astra_63_persistence_has_been_building_rustcraft/) raises the boundary between model generations. Compare [AETHER](https://github.com/ivanfioravanti/aether), [Rift](https://github.com/0xkernveil/Rift) and [astro-tree-rs](https://github.com/yonidavidson/astro-tree-rs) with [the discovery catalogue](https://github.com/coolbat/awesome-gpt-6-3-astra). Follow the original author links since a repository can establish the technology without proving model participation. Use [Afterlight's account](https://developers.openai.com/blog/building-afterlight-with-astra) to test the native-tool versus native-game distinction.

**Return** a project-by-project ledger with separate evidence links for implementation, attribution and outcome. Aim for multiple independent cases in each category where available. Report the search boundary and leave unsupported comparisons unranked. Hand L6 a strong example, a confounded example and a failure or explicit failure-data gap.

## L2

**W2 · Which native languages merit a serious comparison?**

- **L2a · Discover candidates.** Search for production games, simulation libraries, data-oriented tools and native renderers beyond the named examples. Examine at least one credible additional option. Apply identical screening questions to all entrants. Do not select for personal familiarity, local installation or popularity alone.
- **L2b · Compare finalists.** Examine value layout, allocator control, bounds and lifetime checking, aliasing, diagnostics, error handling, generic code, runtime requirements, numerical libraries, debuggers and long-term compatibility. Identify the smallest unavoidable unsafe or platform-specific boundary. Separate language guarantees from one compiler's behavior and common coding conventions.
- **L2c · Test the exclusion logic.** Can platform bindings or a small native adapter remove an apparent blocker? What would it cost in extra builds, ownership rules and agent maintenance? Compare a single language with a mixed approach only where there is a concrete advantage.

**Leads to verify.** [Box2D's C rewrite](https://box2d.org/posts/2024/08/releasing-box2d-3.0/), [Jolt's repository](https://github.com/jrouwe/JoltPhysics), [Zig's overview](https://ziglang.org/intro/overview/), [Odin's overview](https://odin-lang.org/docs/overview/) and [Rust's concurrency rules](https://doc.rust-lang.org/stable/nomicon/send-and-sync.html). Keep examples of general engineering feasibility separate from L1's model-specific data.

**Return** an inclusive longlist, a reasoned shortlist, a row for every exclusion and the evidence that could reinstate it. Share stable candidate names with L3–L6 early. Record contrary evidence for the apparent favorite.

## L3

**W3 · What determines actual simulation throughput?**

- **L3a · Compute.** For cases A and B investigate vectorization, strict floating-point behavior, math-library variability, layout and alignment, aliasing, branch costs and inspection of generated code. Consider ARM64 and x86-64 separately. Identify compiler options that change numerical semantics.
- **L3b · Scheduling.** Compare worker-pool and dependency management options under many independent batches versus one connected graph. Include memory bandwidth, task overhead, contention, allocator pressure, deterministic reduction order and false sharing. Investigate safety of concurrent mutation in case C.
- **L3c · Fairness.** Check whether an apparent advantage survives equal algorithms, workload, precision, error limits, optimization settings and data movement. Flag results comparing different algorithms or measuring startup alone. Explain where a native language feature would matter more than a change in algorithm.

**Leads to verify.** [Rust's architecture-specific intrinsics](https://doc.rust-lang.org/std/arch/), [Zig's language reference](https://ziglang.org/documentation/), [Odin's data layout facilities](https://odin-lang.org/docs/overview/) and [Box2D's determinism notes](https://box2d.org/posts/2024/08/determinism/). Seek similarly specific compiler evidence for each finalist.

**Return** a case-by-candidate matrix and a future apples-to-apples test specification. Include reference outputs or error bounds, input sizes spanning cache and memory, compiler versions and flags, worker-count sweep and distributions of end-to-end cost. State which comparisons current evidence cannot settle.

## L4

**W4 · How much live replacement is practical?**

- **L4a · Linking.** Compare supported native shared-library formats, calling conventions, symbol visibility, compile and link iteration, ABI stability, allocator ownership, code signing and unloading on target platforms. Include native static release options. Distinguish loading symbols from safely replacing code that owns state.
- **L4b · Failure cases.** Trace case D through a compatible change, layout mismatch, failed build, active worker, stale callback, changed persisted state and rollback. Ask what can remain resident and what must restart. Include assets, shader changes and in-flight GPU work separately.
- **L4c · Cost.** Compare coarse module calls, smaller dynamic boundaries, asset-only reload and fast restart with state restore. Identify which choices inhibit inlining, link-time optimization or debugging, and whether that cost remains in a shipping build.

**Leads to verify.** [Odin binding conventions](https://odin-lang.org/news/binding-to-c/), an [Odin reload example](https://github.com/karl-zylinski/odin-raylib-hot-reload-game-template), [Rust linkage](https://doc.rust-lang.org/reference/linkage.html) and [ABI rules](https://doc.rust-lang.org/reference/items/external-blocks.html), [Zig's C exports](https://ziglang.org/intro/overview/), [CMake module libraries](https://cmake.org/cmake/help/latest/command/add_library.html) and [SDL object loading](https://wiki.libsdl.org/SDL3/SDL_LoadObject). None establishes a full game reload on its own.

**Return** a reload feasibility matrix by language, platform and change type. For each cell distinguish seamless replacement, explicit migration, restart and insufficient evidence. Include a failure timeline and a future test for zero residual release overhead.

## L5

**W5 · Which dependencies are worth their cost?**

- **L5a · Graphics.** Trace native Metal and Vulkan access for each finalist, including window surfaces, device access, shader and pipeline creation, resource lifetime, platform fallback and profiling. Compare direct shading languages with a common source compiled to native targets. Check feature and layout parity using case E.
- **L5b · Build or adopt.** Scope libraries for math, sparse solves, rigid contact, scheduling, asset import, UI, scripting, networking, tests and profiling. For each major category compare a small owned implementation, a thin binding or tool and an existing library where relevant. Distinguish an offline tool, test oracle and runtime dependency. A simulator may be useful solely as a reference.
- **L5c · Admission test.** Document integration and maintenance cost, license and redistribution terms to verify, supported platforms, allocation policy, threading control, reproducibility and evidence of performance on relevant work. Require a compelling fit before recommending adoption. If no credible performance comparison exists, specify the test and keep the decision open. Investigate a general game engine only if a critical capability appears otherwise unavailable.

**Leads to verify.** [Apple Metal-cpp](https://developer.apple.com/metal/cpp/), [ash](https://github.com/ash-rs/ash), [objc2-metal](https://docs.rs/objc2-metal/latest/objc2_metal/), [Odin's graphics packages](https://odin-lang.org/), [SDL Metal](https://wiki.libsdl.org/SDL3/SDL_Metal_CreateView) and [Vulkan surfaces](https://wiki.libsdl.org/SDL3/SDL_Vulkan_CreateSurface), [Slang targets](https://shader-slang.org/slang/user-guide/targets.html) and [SPIRV-Cross](https://github.com/KhronosGroup/SPIRV-Cross). Check current status before recommending any tool.

**Return** a dependency ledger with one of “own”, “candidate”, “reference only”, “defer” or “reject” per entry, the reason, the lowest-cost alternative and a reversal condition. Identify any language-specific integration penalty without double-counting it in L2.

## L6

**W6 · How will several coding agents work effectively?**

- **L6a · Independent workflow review.** Before reading L1, examine development feedback, reproducible builds, test isolation, static checks, source navigation, dependency churn, diagnostics and how language tooling catches competing edits. Seek evidence specific to Astra and Sol and clearly distinguish general engineering judgment.
- **L6b · Future controlled comparison.** Design equivalent tasks for case C, a numeric regression in A, an ownership error in D and a rendering bug in E. Use the same specification, prior context, model version, budget and independent hidden checks. Counterbalance task order and repeat runs. Record time to first correct result, review effort, regressions, build waits and resources consumed. Exclude failures attributable solely to missing local setup from language scoring. Do not run the trial yet.
- **L6c · Synthesis.** After peer checks, reconcile model evidence with the engineering constraints. Record which conclusions rest on creator anecdotes, inspectable code, measured comparisons or inference. Avoid inventing scores for missing data.

**Return** a reproducible comparison protocol and a future synthesis format. Show how the recommendation changes when prioritizing runtime, agent maintenance or reload speed. The later decision should name a primary language, a credible runner-up, proposed major dependencies, unresolved risks and the smallest test capable of reversing the choice. If evidence is too weak to choose, identify the exact tie instead of declaring a winner by popularity.
