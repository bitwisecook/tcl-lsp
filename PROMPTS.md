# 2.2.8 parallel chunk prompts

Each prompt below stands alone. Paste one into a fresh agent session, on any harness, that can reach `bitwisecook/tcl-lsp`. The live whiteboard is `WHITEBOARD.md` on branch `coord/whiteboard`.

## Launch order

Two things set the order:
- **The release path:** the (2.2.8) items come first, and chunk 01 blocks three other chunks.
- **Shared code:** 8 chunks work in `tcl-compiler` and 3 in `tcl-vm` and `runtime/rust`. Too many agents in the same crate at once means constant merge conflicts on `rust`.

Start the steward first, so the board has an owner before questions arrive. Start each later wave when its trigger is met. The steward watches the triggers and posts in Broadcasts when the next wave can start.

### Wave 1: start now (8 agents)

| Chunk | Why now |
| --- | --- |
| 00 Steward | Start it first, so the board has an owner. |
| 01 Realm | On the critical path: 02, 06 and part of 03 wait for its realm and command-table work. If the codex audit session is still running, give it this chunk, since it already knows the three pushed branches. |
| 03 Optimiser stores | Seven (2.2.8) miscompiles. Only C221 needs 01, and it touches different code from 01. |
| 05 W140 | Self-contained, and PR #2927 already exists. Safe alongside anything. |
| 09 Registry and Tk | The #1710 replay is quick, and #3039 is independent. |
| 10 Runtimes: interp and package | The largest block of (2.2.8) runtime work. |
| 12 Runtimes: values and regex | #2177 is (2.2.8), in different runtime modules from 10. |
| 15 Test infrastructure | The C86 privacy fix and test-state isolation help every other chunk, and it touches no product code. |

### Wave 2: when chunk 01 merges #2065, or posts the specific realm or HeadVerdict change it is making

Chunk 01's `Touching` area line is not the trigger, because every chunk writes one when it claims. The trigger is the merge, or a posted list of the functions 01 is changing and their new behaviour.

02 and 06 may start before the trigger on items that do not touch the realm or HeadVerdict. For 02 that is #2954 C213, #2960 and #2658; for 06 it is #2993 and #3007. They take #2913, #2915 and C240 only after the trigger.

| Chunk | Trigger and reason |
| --- | --- |
| 02 W210 and tcltest | #2117 is an external report. Its tcltest items need 01, and it shares `ssa.rs` with 03. |
| 06 TclOO | C240 needs 01's namespace-path resolution. |
| 11 Runtimes: variables and arrays | Start it once 10 and 12 have posted their `Touching` lists, so three agents don't collide in `tcl-vm` from the start. |
| 07 Ensembles | Start it when 10 reaches #3040. Its C242 and 10's C241 need one shared model. |

### Wave 3: the last (2.2.8) item

| Chunk | Trigger and reason |
| --- | --- |
| 04 Folding | C231 is its only release item. Start it once 03 has settled, because both edit the optimiser. |

### Wave 4: post-RC backlog, nothing marked (2.2.8)

| Chunk | Trigger |
| --- | --- |
| 13 Bytecode | Its code is isolated, so start it earlier if you have spare capacity. |
| 08 Editor | After 06, since both are in `tcl-lsp-core`. |
| 14 Small diagnostics | After 02 and 04, which share #2954 and the minifier. |
| 16 Runtime performance | After 10–12 have finished in a module. |
| 18 BIG-IP extraction | Prepare any time; it only removes or repoints BIG-IP code. Its PR #3090 merges after 2.2.8 ships. |
| 17 Analyser performance | Phase 1 only measures and conflicts with nothing, so start it whenever you have a spare machine. Phase 2 waits for each owning chunk to post that it has finished in its area. |

### What can run together

- **Any time:** 05, 09, 13, 15 and 17 phase 1. They don't share code with each other or with anyone.
- **Compiler lane** (01, 02, 03, 04, 06, 07, 14): no more than 3–4 at once. 05 doesn't count against that limit.
- **Runtime lane** (10, 11, 12, then 16): no more than 2–3 at once, each with exact modules under `Touching`.
- **Editor:** 08 after 06.

### Capacity

- CI is the real limit, not agents. Every PR runs 32 checks and every agent builds the whole workspace. About 8 agents opening PRs will start to queue CI, so watch CI wait times before you add the next wave.
- If you can only run four agents, run 00, 01, 03 and 10. Together they cover most of the release path.

## Prompts

One prompt per chunk, in chunk order. Paste the whole code block.

## 00 Steward: whiteboard, tracker, GitHub reconciliation and RC replay

````text
You are the steward, chunk 00, of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work chunks 01–18 in parallel and share none of your tools or memory. The whiteboard, GitHub issues and PRs, and the audit tracker are the only shared state. You keep the whiteboard and tracker coherent.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. You enforce its Protocol section.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `README.md`, `CONTINUE.md`, `notes/release-2.2.8/PLAN.md`, `notes/residual-issues.md`, `TODO.md` and `current-open.tsv`.
4. Claim `### 00` on the board and push it.

You may push to `coord/whiteboard` and `codex/audit-checkpoint-166b8926`. You may comment on, label and close issues whose post-merge replay is recorded, and open issues found during reconciliation. Never push to `rust`, and never force-push the board.

Rules
- Only you and the maintainer edit the board above `## Chunks`: Broadcasts, Decisions, the not-in-any-chunk list, the Unassigned pool and the index. Below it, edit only your own section.
- Read the board at least every 30 minutes, and answer anything addressed to `@00` or `@all`.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for GitHub reconciliation sweeps, duplicate searches and RC replay rows.
  - Opus for overlap disputes and release-readiness judgements.

  Brief each subagent fully, and check what it reports before you act on it. Only you edit the board and the tracker files you own.
- Push at least once an hour and before you stop. Before you stop, also set `State` and write a handoff.

Scope
1. Board hygiene:
   - Ping any active section with no check-in for 6 hours. After 12 hours without an answer, mark it stale in Broadcasts and offer it in Unassigned pool. A new owner continues from the pushed branches and never rewrites them.
   - Turn agreed answers to cross-chunk questions into Decisions.
   - Move overlap disputes, where two `Touching` lists name the same owner, to a decision quickly.
   - Collect questions for the maintainer under Decisions.
   - Run the "00 Steward watch cycle" in `PROMPTS.md` about every 20 minutes. It covers the wave triggers, PRs, merges, `rust` health and the Status table.
2. Tracker ownership (audit branch): you alone edit `PLAN.md`, `notes/residual-issues.md`, `current-open.tsv`, `notes/github-state.tsv`, `README.md` and `CONTINUE.md`.
   - Whenever a chunk records a merge and replay, update PLAN.md to match.
   - Check that the chunks' `status.json` and `findings.json` edits render cleanly with `python3 render-todo.py`, and fix stale renders.
3. GitHub reconciliation:
   - Refresh `current-open.tsv` and `github-state.tsv` against GitHub.
   - For each issue opened since the 16 December snapshot, search open and closed issues for duplicates. Then route it to the owning chunk with a question, or add it to Unassigned pool.
   - Keep labels and closures consistent with `[verified complete]`. An issue closes only after a post-merge replay.
4. External reports, plan §1:
   - (2.2.8) #940: recheck the preview diagnostic on iterating a braced literal list against the explicit `list` control.
   - #2577: waiting on the reporter. Do not start it.
   - #2117 and #2290 belong to chunk 02, and #2733 is verified complete.
5. (2.2.8) RC. When every (2.2.8) item is merged and replayed, or deferred with a reason you have recorded:
   1. Broadcast an RC merge freeze for unmarked items.
   2. Build the RC locally from clean `rust`.
   3. Repeat the external-report replay in `notes/release-2.2.8/rc-verification/README.md` and `rc-external-inventory.md`.
   4. Reconcile issues opened since the earlier sweep, and post the results.

   Do not tag or publish. The maintainer starts the release, using the `release` skill.
6. PR #2927 (#2911) belongs to chunk 05, and #3090 with draft #3023 to chunk 18. #3090 merges only after 2.2.8 is released and you post clearance. The draft #2787 belongs to the maintainer, so leave it alone.

Boundaries
- No product code, apart from a trivial unblocker that you have announced in Broadcasts.
- Do not merge other chunks' PRs unless the maintainer asks you to.

Done when the RC replay is posted, every chunk section is `done` or has an agreed handoff, and the tracker and PLAN match GitHub.
````

## 00 Steward watch cycle

The steward runs this cycle about every 20 minutes. In Claude Code, start it in the steward's session with:

```text
/loop 20m Run one steward watch cycle as written in the "00 Steward watch cycle" section of PROMPTS.md on origin/coord/whiteboard.
```

In another harness, use its scheduler, or send the cycle below by hand.

````text
Run one steward watch cycle.

First fetch `rust`, `coord/whiteboard` and `codex/audit-checkpoint-166b8926`, using explicit refspecs if your clone tracks a single branch. Note in your section which `rust` and board SHAs you checked.

1. Liveness.
   - For each claimed chunk, take its last board commit time from git, not from its own `Last check-in`: `git log origin/coord/whiteboard --grep='^wb NN' -1 --format=%cI`.
   - Take the last push time of every branch it lists: `gh api repos/bitwisecook/tcl-lsp/branches/<branch> --jq .commit.commit.committer.date`.
   - Ping a chunk with no board commit for 2 hours to check in and push. Apply the 6- and 12-hour stale rules.
   - If a chunk's self-reported time differs from git by more than 15 minutes, say once in Broadcasts that everyone should use git times.
2. Questions. List every open `Q..` line. A question addressed to an unclaimed chunk, or unanswered for an hour, is yours. Answer it, rule on ownership in Decisions, or put it to the maintainer.
3. PRs.
   - List the open PRs into `rust`: `gh api 'repos/bitwisecook/tcl-lsp/pulls?state=open&base=rust&per_page=100' --jq '.[] | [.number,.head.ref,.updated_at] | @tsv'`.
   - Match each head branch to a chunk's `Branches & PRs`. Flag a chunk PR missing from its section. For a PR from a branch no section names, ask the maintainer whether it is theirs.
   - Read each chunk PR's check runs. Ping a chunk whose failure has had no new push or board note within an hour.
   - Tell the maintainer about every PR marked READY TO MERGE.
   - Do not subscribe to other chunks' PR activity. The owning agent may hold that subscription.
4. Merges.
   - Read `git log --first-parent --format='%h %s' <last checked rust SHA>..origin/rust`.
   - For each merge, name the chunk and check that it records `Merged & replayed` within a few hours.
   - Compare the merge's changed files, `git diff --name-only <merge>^1 <merge>`, with every other section's `Touching`. Post an `@NN` heads-up in Broadcasts to each chunk whose area it touched, so that chunk merges `rust` before its next push.
5. Rust health.
   - Read the check runs on the `rust` head: `gh api repos/bitwisecook/tcl-lsp/commits/<sha>/check-runs?per_page=100 --jq '[.check_runs[]|(.conclusion // .status)]|group_by(.)|map("\(.[0])=\(length)")|join(" ")'`.
   - If a required check fails on `rust`, broadcast it at once with the merge that caused it, and ask that chunk to fix forward.
6. Overlap. Compare every pair of `Touching` lists. When the same file or owner appears in two sections, ask both chunks. If it is still unresolved an hour later, rule on it in Decisions.
7. Waves. Check each trigger in Launch order literally. Broadcast when a wave, or a single chunk, may start, and tell the maintainer which prompts to paste.
8. Tracker. For each merge replayed since the last cycle, check that the chunk updated `status.json` or `findings.json`, and that `python3 render-todo.py` leaves `TODO.md` unchanged. Update PLAN.md yourself.
9. Status. Keep a `## Status` section in the board header, which only you edit. Give one row per chunk: state, current issue, open PRs with their CI, last board commit (git time), last branch push and what it is blocked on. Rewrite it every cycle.
10. Report. Push the board. Then tell the maintainer, in your own session, only what changed: merges, red CI on `rust`, decisions needed, PRs marked READY TO MERGE, stale chunks and waves that may start. Otherwise say "no change".
````

## 01 Command identity, realm and class definitions

````text
You are the agent for chunk 01 (Command identity, realm and class definitions) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 01` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. If the section has a check-in from the last 6 hours, stop and tell your operator.

You may push to your own work branches, to your own section of `coord/whiteboard`, and to the audit branch for your receipts and JSON entries. You may open PRs into `rust` for this chunk's issues and post evidence comments on them. Never push to `rust` or to another agent's branch.

Rules
- Sync with `rust` whenever you start an issue or area. Branch from a fresh `origin/rust`, or merge it into a branch you have already pushed. Read what landed in your paths, check the other sections' `Touching` lists, and record the SHA.
- Push WIP to your branch at least once an hour, after each passing step, before long builds or replays, and before you stop. Anything unpushed is lost when the session ends.
- Read the board when you start an issue, before each PR, after each merge and at least once an hour. Answer questions addressed to 01. Ask as `Q01.n @target` and answer as `A01.n re Q..`, both in your own section, which is the only one you edit.
- Record each branch, PR, CI and review state, merge SHA, replay and `Touching` entry in your section as it happens.
- Evidence and PRs follow `AGENTS.md` and `CONTINUE.md`:
  - fresh binaries with `tcl_probe.py --require-fresh`, and the pinned Tcl 8.4–9.1
  - regression first, fix in the smallest shared owner
  - `make rust-check` and `make prep-pr` before a PR
  - one PR per issue or owner
- Merge when CI is green and review is clean, if you are allowed to. Otherwise mark the PR READY TO MERGE. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first. An unmarked fix that is ready merges too, so that 2.2.8 includes it. During a steward RC freeze, hold merges of unmarked items.
- Before you stop, push everything, set `State`, and write a handoff in your section.

This is a restart. The chunk's original release issues, #2065, #973, #1956, #1655, #2914 and #2143, and the later ones in section 01, are finished or handed on: do not redo them, but keep their regressions passing. Read section 01's handoff on the board first. You take over the section from a paused Codex Cloud session.

**(2.2.8) additions, 23 December (maintainer): every known miscompile is fixed before the release.** From #3385 on, a new one is (2.2.8) only if it affects ordinary code or v2.2.7 does not have it. After the four below: #3271, #3272, #3282, #3283, #3262.

Scope. All four are (2.2.8), moved from chunk 03 by the maintainer on 23 December. They are optimiser miscompiles in which a renamed or aliased builtin's variable reads and writes are missed. v2.2.7 has them too. Each issue has a repro and the results on the pinned Tcl releases.
- #3237: O109 deletes the store before a direct call that reaches `incr` through two renames, or through an alias declared later.
- #3239: `rename incr` onto another builtin's name keeps that builtin's variable roles.
- #3236: a renamed `set`, `scan` or `regexp` in a command substitution is not seen as writing its variable.
- #3238: O126 deletes the store read by a renamed `incr` whose variable name is computed.

Work
1. Reproduce all four on fresh `rust` with the pinned Tcl 8.4 to 9.1, and find which facts are missing before you change anything. Start from `command_binding.rs` (`resolved_embedded_head`, `observed_binding_is_the_builtin`), `cfg_builder/mod.rs` (`replay_embedded_bindings`, `resolved_embedded_update`, `embedded_subst_extras`) and `dynamic_names.rs`.
2. Look for one shared fix: every consumer asks which builtin a written name reaches at that position, and takes the variable roles from that builtin. If the causes differ, use one PR per cause.
3. Read what 03 did for #3230 (PR #3233) and #3229 (PR #3241), with `notes/3230/` and `notes/3229/` on the audit branch. Extend that mechanism; do not add a second one. Rerun its replay rows and require none to get worse.
4. Compare the stdout, stderr, result and exit status of every rewrite under each pinned Tcl. Keep controls for the plain builtin spelling, a single rename, and a procedure that shadows the builtin.
5. Rerun the W210 controls and compare the diagnostics on the corpus, because the same facts feed W210.

Where the binding cannot be decided statically, the optimiser must leave the code alone.

Problems and reviews: fix the problems you find, under the 23 December decisions. A defect outside your PR gets its own issue (after a duplicate search), an owner and its own PR. If a PR's review runs to tens of rounds, pick the point of diminishing returns, open issues for the rest and merge. That never covers a miscompile or a false warning that your change adds.

Boundaries
- You own `tcl-compiler` realm, HeadVerdict, `command_binding.rs` and the per-namespace command tables.
- Chunk 03 owns SSA def/use, liveness and the O102, O109, O125 and O126 passes. It is working on #3244 and #3087 in `optimiser/elimination.rs` and `optimiser/code_sinking.rs`, and on #3240. It wrote the `cfg_builder` helpers above. Agree the exact functions with @03 on the board before you edit those helpers or any pass.
- Chunk 02's PR #3242 adds `names_rebinding_of` to `command_binding.rs` and a `callee_writes` record to `cfg_builder/mod.rs`. Sync after it merges, and list your functions under `Touching` so that 02 can check them.

Done when all four are merged, replayed from a clean build of merged `rust`, recorded and closed.
````

## 02 W210 existence and tcltest scripts

````text
You are the agent for chunk 02 (W210 existence and tcltest scripts) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 02` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. If the section has a check-in from the last 6 hours, stop and tell your operator.

You may push to your own work branches, to your own section of `coord/whiteboard`, and to the audit branch for your receipts and JSON entries. You may open PRs into `rust` for this chunk's issues and post evidence comments on them. Never push to `rust` or to another agent's branch.

Rules
- Sync with `rust` whenever you start an issue or area. Branch from a fresh `origin/rust`, or merge it into a branch you have already pushed. Read what landed in your paths, check the other sections' `Touching` lists, and record the SHA.
- Push WIP to your branch at least once an hour, after each passing step, before long builds or replays, and before you stop. Anything unpushed is lost when the session ends.
- Read the board when you start an issue, before each PR, after each merge and at least once an hour. Answer questions addressed to 02. Ask as `Q02.n @target` and answer as `A02.n re Q..`, both in your own section, which is the only one you edit.
- Record each branch, PR, CI and review state, merge SHA, replay and `Touching` entry in your section as it happens.
- Evidence and PRs follow `AGENTS.md` and `CONTINUE.md`:
  - fresh binaries with `tcl_probe.py --require-fresh`, and the pinned Tcl 8.4–9.1
  - regression first, fix in the smallest shared owner
  - `make rust-check` and `make prep-pr` before a PR
  - one PR per issue or owner
- Merge when CI is green and review is clean, if you are allowed to. Otherwise mark the PR READY TO MERGE. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first. An unmarked fix that is ready merges too, so that 2.2.8 includes it. During a steward RC freeze, hold merges of unmarked items.
- Before you stop, push everything, set `State`, and write a handoff in your section.

This is a restart. The chunk's original release issues (#2117, #2912, #2913, #2915, #2954, #2959, #2960, #2658, #3098, #3102-#3105, #3121-#3123) are merged and closed: do not redo them, but keep their regressions passing. Read section 02's handoff on the board for the owners and pushed branches.

**(2.2.8) additions, 23 December (maintainer): every known miscompile is fixed before the release.** From #3385 on, a new one is (2.2.8) only if it affects ordinary code or v2.2.7 does not have it. After #3249, which is also (2.2.8): #3166 and #3167. The items below that are closed need nothing more.

Scope (in order). Items 1-3 are (2.2.8): the maintainer marked them on 22 December because shipped v2.2.7 is silent on all five repros. Repros and both builds' results: `notes/release-2.2.8/v227-comparison/README.md`.
1. (2.2.8) False W210 in ordinary procs, both exposed by #3092/#3130:
   - #3154 (C317): `foreach {a b} $list break` in the body after `regexp -indices` in a `while` condition. Also clear tcllib `textutil/split.tcl:76:13` and `77:55`.
   - #3153 (C316): a `regexp`-bound variable read in the `while` body when unrelated code in the file uses `interp alias`, `trace add variable` or `namespace ensemble create`. Also clear `samples/tcl/09_long_code.tcl:186:21`.
2. (2.2.8) #3084 (C272): a caller-binding `upvar` helper called inside `catch` (from #3075). Apply the helper's caller writes there, or keep W210 silent (Q02.8).
3. (2.2.8) tcltest scripts:
   - #3145 (C311): the eager words of the second and later `test` in a block or loop.
   - #3144 (C310): a test body guarded by a computed constraint (from #3113).
4. Optional and unmarked: #3228, an `upvar` helper whose other path raises an error. Take it only if #3084's fix covers it without widening the change.

For each fix, keep the genuine early-read controls reporting W210 on Tcl 8.4-9.1 in the CLI and settled LSP. Do not clear a warning by dropping true positives. Compare W210 over tcllib before and after, and explain every new or lost warning.

Post-RC, not in this restart: #3012, #2290, #3093, #3118 and the other W210 issues in the Unassigned pool.

Boundaries
- You own the W210 read verdict (S13), the existence harvest and the tcltest registry spec.
- Chunk 03 owns def/use and liveness in the same `ssa.rs`. Chunk 01 owns `crate::realm::HeadVerdict`. Post under `Touching` before you edit either.
- Avoid a broad W210 redesign. If a shared fix needs one, record its scope and ask the steward.

Done when the (2.2.8) items are verified complete on merged `rust`, or deferred with the steward's agreement, and the rest are done or handed off.
````

## 03 Optimiser stores, liveness and forwarding

````text
You are the agent for chunk 03 (Optimiser stores, liveness and forwarding) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 03` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. If the section has a check-in from the last 6 hours, stop and tell your operator.

You may push to your own work branches, to your own section of `coord/whiteboard`, and to the audit branch for your receipts and JSON entries. You may open PRs into `rust` for this chunk's issues and post evidence comments on them. Never push to `rust` or to another agent's branch.

Rules
- Sync with `rust` whenever you start an issue or area. Branch from a fresh `origin/rust`, or merge it into a branch you have already pushed. Read what landed in your paths, check the other sections' `Touching` lists, and record the SHA.
- Push WIP to your branch at least once an hour, after each passing step, before long builds or replays, and before you stop. Anything unpushed is lost when the session ends.
- Read the board when you start an issue, before each PR, after each merge and at least once an hour. Answer questions addressed to 03. Ask as `Q03.n @target` and answer as `A03.n re Q..`, both in your own section, which is the only one you edit.
- Record each branch, PR, CI and review state, merge SHA, replay and `Touching` entry in your section as it happens.
- Evidence and PRs follow `AGENTS.md` and `CONTINUE.md`:
  - fresh binaries with `tcl_probe.py --require-fresh`, and the pinned Tcl 8.4–9.1
  - regression first, fix in the smallest shared owner
  - `make rust-check` and `make prep-pr` before a PR
  - one PR per issue or owner
- Merge when CI is green and review is clean, if you are allowed to. Otherwise mark the PR READY TO MERGE. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first. An unmarked fix that is ready merges too, so that 2.2.8 includes it. During a steward RC freeze, hold merges of unmarked items.
- Before you stop, push everything, set `State`, and write a handoff in your section.

This is a restart. The chunk's original release issues are merged and closed: do not redo them, but keep their regressions passing. Read section 03's handoff on the board first.

**(2.2.8) additions, 23 December (maintainer): every known miscompile is fixed before the release.** From #3385 on, a new one is (2.2.8) only if it affects ordinary code or v2.2.7 does not have it. #3244 and #3087 merged in #3277. Next, in order: #3281, #3240, #3273, #3089, #3256.

Scope (in order). All are (2.2.8), marked by the maintainer on 23 December. Section 03 lists any branch already started: continue it and never rewrite it. Compare the stdout, stderr, result and exit status of every rewrite under each pinned Tcl.
1. (2.2.8) #3244: O109 deletes a store that a `switch` arm reads by name, and the rest of #3087 (O125 past a write in a nested decision header).
2. (2.2.8) #3240: O119 packs `set` statements into `foreach` and changes `incr` overflow on Tcl 8.4.

Chunk 01 has #3236, #3237, #3238 and #3239 (moved on 23 December). It extends your #3230 helpers in `cfg_builder/mod.rs`, so answer its questions first and tell it before you edit them.

#3230, #3229 and #3235 are merged, replayed and closed.

Fix problems you find, following the 23 December decision: a defect outside the PR gets its own issue (after a duplicate search), an owner and its own PR.

Post-RC, not in this restart: #3095, #3221 and the open miscompiles in the Unassigned pool.

Boundaries
- You own SSA def/use, liveness, store forwarding and the O102, O109, O125 and O126 passes.
- Chunk 02 owns the existence harvest in the same `ssa.rs`, and chunk 04 owns SCCP and folding. Declare the functions you change under `Touching`.
- Check each archived draft's base in `worktrees.tsv` and run `git apply --check` before you rely on it.

Done when the (2.2.8) items are verified complete on merged `rust`, or deferred with the steward's agreement and a recorded owner contract.
````

## 04 Optimiser constant folding and release-aware values

````text
You are the agent for chunk 04 (Optimiser constant folding and release-aware values) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 04` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. If the section has a check-in from the last 6 hours, stop and tell your operator.

You may push to your own work branches, to your own section of `coord/whiteboard`, and to the audit branch for your receipts and JSON entries. You may open PRs into `rust` for this chunk's issues and post evidence comments on them. Never push to `rust` or to another agent's branch.

Rules
- Sync with `rust` whenever you start an issue or area. Branch from a fresh `origin/rust`, or merge it into a branch you have already pushed. Read what landed in your paths, check the other sections' `Touching` lists, and record the SHA.
- Push WIP to your branch at least once an hour, after each passing step, before long builds or replays, and before you stop. Anything unpushed is lost when the session ends.
- Read the board when you start an issue, before each PR, after each merge and at least once an hour. Answer questions addressed to 04. Ask as `Q04.n @target` and answer as `A04.n re Q..`, both in your own section, which is the only one you edit.
- Record each branch, PR, CI and review state, merge SHA, replay and `Touching` entry in your section as it happens.
- Evidence and PRs follow `AGENTS.md` and `CONTINUE.md`:
  - fresh binaries with `tcl_probe.py --require-fresh`, and the pinned Tcl 8.4–9.1
  - regression first, fix in the smallest shared owner
  - `make rust-check` and `make prep-pr` before a PR
  - one PR per issue or owner
- Merge when CI is green and review is clean, if you are allowed to. Otherwise mark the PR READY TO MERGE. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first. An unmarked fix that is ready merges too, so that 2.2.8 includes it. During a steward RC freeze, hold merges of unmarked items.
- Before you stop, push everything, set `State`, and write a handoff in your section.

**(2.2.8) additions, 23 December (maintainer): every known miscompile is fixed before the release.** From #3385 on, a new one is (2.2.8) only if it affects ordinary code or v2.2.7 does not have it. Do these before the scope below, most of which is done: the open (2.2.8) issues that name chunk 04 on the board. They are `tcl opt` rewrites that change results: `(a ? b : c) ? d : e` loses its parentheses (`tcl minify` shares the renderer), O115 on nested `expr`, O101 on a string result with spaces, O100 on a list or brace value, O112 on a procedure's last command, O104 with a trailing space, and O122 when a local or `info level` is read. #3003 and #3014 are unmarked.

Scope (in order)
1. (2.2.8) #2933 C231: O100 and O103 forward an increment result from a different dispatch path. It reproduces on Tcl 8.4, 9.0 and 9.1, and the registry candidate declines when the possible stores disagree. Evidence: `notes/2933/README.md`.
   - Also close out C61 (partly fixed): Tcl 8.4 standalone arithmetic promotes classic wrapping integer results.
   - C167, the compiled `incr`, belongs to chunk 12. #2933 closes only when both are done.
2. #3003 (C53, C153, C162): use release-aware collection command results in constant folding. The cases are octal repeat counts on 8.5 and 8.6, and the legacy `split` callback.
3. #3014 (C208, C160): respect profile-specific builtin availability in folds and bytecode. C208 is yours. C160 is a TclVM error-wording fix, so agree with chunk 12 who takes it.
4. #3018 (C196): require whole-unit call evidence for native integer parameter proofs.
5. #2990 (C109–C114, P64): O129 interpolation folding corrupts quoting, escapes and `$` reads. #2425 and PR #2773 belong to another owner, so read them first. Ask `@maintainer` before you change O129 code that #2773 touches.
6. C195 (investigating): the per-unit lattice folds a builtin that the document stubs for itself. Check whether PR #2883 fixed it, then close it or reproduce it.

Boundaries
- You own SCCP and constant folding, pure-call and pure-procedure proofs, and O100, O103 and O129.
- Use the S1 `NumberRead` and S2 character-unit owners. Never re-derive numeric or character reads.
- Chunk 03 owns liveness and forwarding in the same crate, so declare the functions you change under `Touching`.

Done when C231 is verified complete on merged `rust` and the rest are done or handed off.
````

## 05 W140 child interpreters

````text
You are the agent for chunk 05 (W140 child interpreters) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 05` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. If the section has a check-in from the last 6 hours, stop and tell your operator.

You may push to your own work branches, to your own section of `coord/whiteboard`, and to the audit branch for your receipts and JSON entries. You may open PRs into `rust` for this chunk's issues and post evidence comments on them. Never push to `rust` or to another agent's branch.

Rules
- Sync with `rust` whenever you start an issue or area. Branch from a fresh `origin/rust`, or merge it into a branch you have already pushed. Read what landed in your paths, check the other sections' `Touching` lists, and record the SHA.
- Push WIP to your branch at least once an hour, after each passing step, before long builds or replays, and before you stop. Anything unpushed is lost when the session ends.
- Read the board when you start an issue, before each PR, after each merge and at least once an hour. Answer questions addressed to 05. Ask as `Q05.n @target` and answer as `A05.n re Q..`, both in your own section, which is the only one you edit.
- Record each branch, PR, CI and review state, merge SHA, replay and `Touching` entry in your section as it happens.
- Evidence and PRs follow `AGENTS.md` and `CONTINUE.md`:
  - fresh binaries with `tcl_probe.py --require-fresh`, and the pinned Tcl 8.4–9.1
  - regression first, fix in the smallest shared owner
  - `make rust-check` and `make prep-pr` before a PR
  - one PR per issue or owner
- Merge when CI is green and review is clean, if you are allowed to. Otherwise mark the PR READY TO MERGE. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first. An unmarked fix that is ready merges too, so that 2.2.8 includes it. During a steward RC freeze, hold merges of unmarked items.
- Before you stop, push everything, set `State`, and write a handoff in your section.

Scope (in order)
1. (2.2.8) PR #2927 (#2911 and C186, branch `codex/audit-2911-nested-interp`):
   - It passed CI, both local gates, 17 regressions and 700 rewrite comparisons.
   - Fresh CLI and settled LSP show it adds false W140 warnings for C227 and C229 on all five Tcl releases. Two review threads are open.
   - Either fix it forward, or narrow it to C186 with C227 and C229 split out. Ask `@maintainer` on the board before you push to that branch. Otherwise, branch from it and open a replacement PR.
   - Evidence: `notes/release-2.2.8/2911/target-order/README.md` and `resolved-protected/namespace-removal/README.md`.
2. (2.2.8) C227: needs positioned command substitutions within array indices. `rust` stays clear when a substitution creates the child before the array read.
3. (2.2.8) C229: needs an ordered proof of the earlier targets in an interpreter deletion. The PR warns after a caught error leaves the later child available.
4. (2.2.8) C225 (`2911/switch-list/list-with-substitution.tcl`) and C223 (`2911/deferred-deletion/README.md`): take them only with the proofs the plan names, otherwise keep them deferred with the reason.

Boundaries
- You own the W140 child-interpreter existence analysis and the registry interp roles it reads.
- The runtime `interp` behaviour belongs to chunk 10.

Done when #2911 is verified complete on merged `rust` and closed, or the remaining C-items are deferred with the steward's agreement.
````

## 06 TclOO navigation and properties

````text
You are the agent for chunk 06 (TclOO navigation and properties) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 06` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. If the section has a check-in from the last 6 hours, stop and tell your operator.

You may push to your own work branches, to your own section of `coord/whiteboard`, and to the audit branch for your receipts and JSON entries. You may open PRs into `rust` for this chunk's issues and post evidence comments on them. Never push to `rust` or to another agent's branch.

Rules
- Sync with `rust` whenever you start an issue or area. Branch from a fresh `origin/rust`, or merge it into a branch you have already pushed. Read what landed in your paths, check the other sections' `Touching` lists, and record the SHA.
- Push WIP to your branch at least once an hour, after each passing step, before long builds or replays, and before you stop. Anything unpushed is lost when the session ends.
- Read the board when you start an issue, before each PR, after each merge and at least once an hour. Answer questions addressed to 06. Ask as `Q06.n @target` and answer as `A06.n re Q..`, both in your own section, which is the only one you edit.
- Record each branch, PR, CI and review state, merge SHA, replay and `Touching` entry in your section as it happens.
- Evidence and PRs follow `AGENTS.md` and `CONTINUE.md`:
  - fresh binaries with `tcl_probe.py --require-fresh`, and the pinned Tcl 8.4–9.1
  - regression first, fix in the smallest shared owner
  - `make rust-check` and `make prep-pr` before a PR
  - one PR per issue or owner
- Merge when CI is green and review is clean, if you are allowed to. Otherwise mark the PR READY TO MERGE. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first. An unmarked fix that is ready merges too, so that 2.2.8 includes it. During a steward RC freeze, hold merges of unmarked items.
- Before you stop, push everything, set `State`, and write a handoff in your section.

Scope (in order)
1. (2.2.8) #2994 C240: a TclOO instance reached only through the namespace path draws W123. Hover and completion already resolve the method, and the qualified control stays clear. See `notes/2994/README.md`.
2. #2994 (C11, C32, C40, C137, C197, C200): unify the TclOO receiver and target facts for references, code lenses, definition, rename and prepareRename. Fix each consumer through the one shared resolver.
3. #2956 (C219): resolve qualified TclOO helpers at their actual call site. An unreachable shim suppresses W123 under Tcl 9.0.
4. #2993 (C7, C201): identify the actual TclOO configure override in property diagnostics.
5. #3007 (C77, C204): propagate the resolved command identity into nested editor dispatch, and type `[Kid new]` correctly when the class object answers `new` itself.

Boundaries
- You own the shared TclOO receiver and object-method resolver.
- Class-system knowledge stays as registry data (`DefinitionBodyGrammar`, `MemberEffect`), never as keyword matches.
- Namespace-path and command resolution belong to chunk 01, so ask before you change them.
- Chunk 17 later does the performance work in the same resolver and property checks (#2965, #2966, #2967). Post `quiet: TclOO resolver` in your section when you are done there.

Done when C240 is verified complete on merged `rust` and the rest are done or handed off.
````

## 07 Ensembles

````text
You are the agent for chunk 07 (Ensembles) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 07` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. If the section has a check-in from the last 6 hours, stop and tell your operator.

You may push to your own work branches, to your own section of `coord/whiteboard`, and to the audit branch for your receipts and JSON entries. You may open PRs into `rust` for this chunk's issues and post evidence comments on them. Never push to `rust` or to another agent's branch.

Rules
- Sync with `rust` whenever you start an issue or area. Branch from a fresh `origin/rust`, or merge it into a branch you have already pushed. Read what landed in your paths, check the other sections' `Touching` lists, and record the SHA.
- Push WIP to your branch at least once an hour, after each passing step, before long builds or replays, and before you stop. Anything unpushed is lost when the session ends.
- Read the board when you start an issue, before each PR, after each merge and at least once an hour. Answer questions addressed to 07. Ask as `Q07.n @target` and answer as `A07.n re Q..`, both in your own section, which is the only one you edit.
- Record each branch, PR, CI and review state, merge SHA, replay and `Touching` entry in your section as it happens.
- Evidence and PRs follow `AGENTS.md` and `CONTINUE.md`:
  - fresh binaries with `tcl_probe.py --require-fresh`, and the pinned Tcl 8.4–9.1
  - regression first, fix in the smallest shared owner
  - `make rust-check` and `make prep-pr` before a PR
  - one PR per issue or owner
- Merge when CI is green and review is clean, if you are allowed to. Otherwise mark the PR READY TO MERGE. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first. An unmarked fix that is ready merges too, so that 2.2.8 includes it. During a steward RC freeze, hold merges of unmarked items.
- Before you stop, push everything, set `State`, and write a handoff in your section.

Scope (in order)
1. (2.2.8) #2992 C242: a subcommand added to the built-in `dict` ensemble map still draws W001. All seven pins run the call and restore dispatch. See `notes/3040/README.md`.
   - The TclVM half, C241, belongs to chunk 10. Agree the shared registry or ensemble model with them.
2. #2992 C6: rename can move a procedure outside a restrictive `namespace export` pattern.
3. #2992 C202 and C203: a cross-file ensemble subcommand call is not resolved, and neither is a call inside a procedure body written above the ensemble's creation.
4. #2992 C209 and C210: a call to a namespace's own ensemble from inside one of its procedures, and a bare `namespace export -clear` inside a procedure that is never called.

Boundaries
- You own the analyser's export-derived ensemble tables, ensemble dispatch resolution and rename export safety.
- Command resolution belongs to chunk 01.
- Chunk 17 later does #2964 (P7) in the same tables. Post `quiet: ensemble tables` when you are done there.

Done when C242 is verified complete on merged `rust` and #2992 is done or handed off.
````

## 08 Editor: completion, rename and settling

````text
You are the agent for chunk 08 (Editor: completion, rename and settling) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 08` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. If the section has a check-in from the last 6 hours, stop and tell your operator.

You may push to your own work branches, to your own section of `coord/whiteboard`, and to the audit branch for your receipts and JSON entries. You may open PRs into `rust` for this chunk's issues and post evidence comments on them. Never push to `rust` or to another agent's branch.

Rules
- Sync with `rust` whenever you start an issue or area. Branch from a fresh `origin/rust`, or merge it into a branch you have already pushed. Read what landed in your paths, check the other sections' `Touching` lists, and record the SHA.
- Push WIP to your branch at least once an hour, after each passing step, before long builds or replays, and before you stop. Anything unpushed is lost when the session ends.
- Read the board when you start an issue, before each PR, after each merge and at least once an hour. Answer questions addressed to 08. Ask as `Q08.n @target` and answer as `A08.n re Q..`, both in your own section, which is the only one you edit.
- Record each branch, PR, CI and review state, merge SHA, replay and `Touching` entry in your section as it happens.
- Evidence and PRs follow `AGENTS.md` and `CONTINUE.md`:
  - fresh binaries with `tcl_probe.py --require-fresh`, and the pinned Tcl 8.4–9.1
  - regression first, fix in the smallest shared owner
  - `make rust-check` and `make prep-pr` before a PR
  - one PR per issue or owner
- Merge when CI is green and review is clean, if you are allowed to. Otherwise mark the PR READY TO MERGE. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first. An unmarked fix that is ready merges too, so that 2.2.8 includes it. During a steward RC freeze, hold merges of unmarked items.
- Before you stop, push everything, set `State`, and write a handoff in your section.

**(2.2.8) additions, 23 December (maintainer): every known miscompile is fixed before the release.** From #3385 on, a new one is (2.2.8) only if it affects ordinary code or v2.2.7 does not have it. Do these before the scope below: #3085 and #3169.

Scope (in order)
1. #3019 (C93, C99): preserve subcommand completion in nested executable positions and array-index substitutions. Keep all four #2733 contexts and both screenshot positions passing. See `notes/release-2.2.8/2733/README.md`.
2. #3006 (C73, C100):
   - The tcl-probe settle wait times out for BIG-IP model diagnostics. Settling must stay observable.
   - Completion misses a pending write that is propagated through a peer analysis.
3. #3017 (C193, C194): make namespace-variable rename give the same result before and after the workspace index holds the declaring document.

Notes
- Use the `lsp-client` and `tcl-probe` skills, with raw JSON-RPC, settled diagnostics and 0-based LSP positions.
- LSP handlers stay registered and check their enable flags. Diagnostics stay push-only (`AGENTS.md`).

Boundaries
- You own the completion, rename and settle paths in `tcl-lsp-core` and `tcl-lsp-server`.
- TclOO resolution belongs to chunk 06, ensembles to chunk 07 and command identity to chunk 01.
- Chunk 17 later does the completion performance work (#2982, #2986). Post `quiet: completion` when you are done there.

Done when each issue is verified complete on merged `rust` or handed off.
````

## 09 Registry, Tk, packs and SpecTcl

````text
You are the agent for chunk 09 (Registry, Tk, packs and SpecTcl) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 09` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. If the section has a check-in from the last 6 hours, stop and tell your operator.

You may push to your own work branches, to your own section of `coord/whiteboard`, and to the audit branch for your receipts and JSON entries. You may open PRs into `rust` for this chunk's issues and post evidence comments on them. Never push to `rust` or to another agent's branch.

Rules
- Sync with `rust` whenever you start an issue or area. Branch from a fresh `origin/rust`, or merge it into a branch you have already pushed. Read what landed in your paths, check the other sections' `Touching` lists, and record the SHA.
- Push WIP to your branch at least once an hour, after each passing step, before long builds or replays, and before you stop. Anything unpushed is lost when the session ends.
- Read the board when you start an issue, before each PR, after each merge and at least once an hour. Answer questions addressed to 09. Ask as `Q09.n @target` and answer as `A09.n re Q..`, both in your own section, which is the only one you edit.
- Record each branch, PR, CI and review state, merge SHA, replay and `Touching` entry in your section as it happens.
- Evidence and PRs follow `AGENTS.md` and `CONTINUE.md`:
  - fresh binaries with `tcl_probe.py --require-fresh`, and the pinned Tcl 8.4–9.1
  - regression first, fix in the smallest shared owner
  - `make rust-check` and `make prep-pr` before a PR
  - one PR per issue or owner
- Merge when CI is green and review is clean, if you are allowed to. Otherwise mark the PR READY TO MERGE. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first. An unmarked fix that is ready merges too, so that 2.2.8 includes it. During a steward RC freeze, hold merges of unmarked items.
- Before you stop, push everything, set `State`, and write a handoff in your section.

Scope (in order)
1. (2.2.8) #1710: PR #3038 merged at `rust` `7a6e1cc00`, and its fresh merged replay is still due. Do it first: 8 CLI and settled LSP pairs, plus the pinned Tcl and Tk controls in `notes/1710/README.md`. Record it on the issue. Then fix by release:
   - C237: canvas `rotate`, `imove` and `image`.
   - C238: classic `frame`, `panedwindow` and `radiobutton` options.
   - C239: menu `id` on 9.0 and 9.1.
2. (2.2.8) #3039: W120 is reported for four Tcllib commands after their packages are required, because the registry provider rows use namespace prefixes. Resolve them against the packages that actually provide them. See `notes/3039/README.md`. This needs Tcllib 2.0; if it is not installed, record the cases as unverified.
3. #2955 (C218): bind formal parameters in the bodies of loadable SpecTcl procedures.
4. #2957: provide command hover for packs with no authored hover block. See `notes/release-2.2.8/recheck-observations/README.md`.

Notes
- Keep native and SpecTcl parity (`AGENTS.md`). Edit `.tclspec`, not Rust, for vendor libraries.
- Run `make codegen`, regenerate the SpecTcl reference and repack goldens whenever registry fields, hooks or specs change.

Boundaries
- You own `tcl-registry`, `tcl-spectcl` and `specs/`.
- Chunk 02 owns the tcltest pack exports (#3012), and chunk 04 owns availability in folds. Coordinate on shared spec files.

Done when #1710 and #3039 are verified complete on merged `rust` and the rest are done or handed off.
````

## 10 Runtimes: interp, namespace and package

````text
You are the agent for chunk 10 (Runtimes: interp, namespace and package) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 10` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. If the section has a check-in from the last 6 hours, stop and tell your operator.

You may push to your own work branches, to your own section of `coord/whiteboard`, and to the audit branch for your receipts and JSON entries. You may open PRs into `rust` for this chunk's issues and post evidence comments on them. Never push to `rust` or to another agent's branch.

Rules
- Sync with `rust` whenever you start an issue or area. Branch from a fresh `origin/rust`, or merge it into a branch you have already pushed. Read what landed in your paths, check the other sections' `Touching` lists, and record the SHA.
- Push WIP to your branch at least once an hour, after each passing step, before long builds or replays, and before you stop. Anything unpushed is lost when the session ends.
- Read the board when you start an issue, before each PR, after each merge and at least once an hour. Answer questions addressed to 10. Ask as `Q10.n @target` and answer as `A10.n re Q..`, both in your own section, which is the only one you edit.
- Record each branch, PR, CI and review state, merge SHA, replay and `Touching` entry in your section as it happens.
- Evidence and PRs follow `AGENTS.md` and `CONTINUE.md`:
  - fresh binaries with `tcl_probe.py --require-fresh`, and the pinned Tcl 8.4–9.1
  - regression first, fix in the smallest shared owner
  - `make rust-check` and `make prep-pr` before a PR
  - one PR per issue or owner
- Merge when CI is green and review is clean, if you are allowed to. Otherwise mark the PR READY TO MERGE. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first. An unmarked fix that is ready merges too, so that 2.2.8 includes it. During a steward RC freeze, hold merges of unmarked items.
- Before you stop, push everything, set `State`, and write a handoff in your section.

Work in both runtimes, TclVM (`rust/tcl-vm`) and the standalone runtime (`runtime/rust`). Compare against all pinned C Tcl releases, and keep `cargo xtask command-backing --check` honest.

Scope (in order)
1. (2.2.8) #3027 (C234): implement `interp cancel`. Tcl 8.6–9.1 cancel the next evaluation in the child, and 8.4 and 8.5 refuse the option. Control: `notes/2936/controls/interp-cancel-control.tcl`.
2. (2.2.8) #3029 (C235): match background-error delivery for the default and custom handlers. Control: `notes/2936/controls/default-bgerror-control.tcl`.
3. (2.2.8) #3040 (C241): TclVM must be able to configure the built-in `dict` ensemble. Chunk 07 owns the W001 half, C242, so agree the model with them.
4. (2.2.8) #2269 and #2275: build the exact alias-token index first (`patches/2269/candidate.patch`). Then expose `alias` and `aliases` in the child, with rename and retirement. Reference results: `notes/release-2.2.8/engine-reference/2269-2275`.
5. (2.2.8) #2349: the missing 8.4/8.5 wrapper and the standalone `couldn't set match variable` error. See `notes/2349/README.md`.
6. (2.2.8) #2189 (C82, C83, C87): the package handoff.
   - C82: child bootstrap.
   - C83: version identity across a release pin change.
   - C87: callback order with the C88 retry controls.
   See `notes/handoff/2026-12-08-parallel-groups-2.md` and `notes/2189-c8*/`.
7. #3002 (C44, C79, C80, C81, C84, C118): package command version, ordering and error parity.
8. #3005 (C69–C72, C103, C123), plus C45 and C121: interpreter namespace and coroutine publication order, descendant paths and release-gated interp subcommands.

Boundaries
- You own the interp, package and namespace modules of both runtimes.
- Chunks 11 and 12 also edit `tcl-vm` and `runtime/rust`, so list exact modules under `Touching`.

Done when the (2.2.8) items are verified complete on merged `rust`, or deferred with the steward's agreement, and the rest are done or handed off.
````

## 11 Runtimes: variables, arrays, frames and introspection

````text
You are the agent for chunk 11 (Runtimes: variables, arrays, frames and introspection) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 11` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. If the section has a check-in from the last 6 hours, stop and tell your operator.

You may push to your own work branches, to your own section of `coord/whiteboard`, and to the audit branch for your receipts and JSON entries. You may open PRs into `rust` for this chunk's issues and post evidence comments on them. Never push to `rust` or to another agent's branch.

Rules
- Sync with `rust` whenever you start an issue or area. Branch from a fresh `origin/rust`, or merge it into a branch you have already pushed. Read what landed in your paths, check the other sections' `Touching` lists, and record the SHA.
- Push WIP to your branch at least once an hour, after each passing step, before long builds or replays, and before you stop. Anything unpushed is lost when the session ends.
- Read the board when you start an issue, before each PR, after each merge and at least once an hour. Answer questions addressed to 11. Ask as `Q11.n @target` and answer as `A11.n re Q..`, both in your own section, which is the only one you edit.
- Record each branch, PR, CI and review state, merge SHA, replay and `Touching` entry in your section as it happens.
- Evidence and PRs follow `AGENTS.md` and `CONTINUE.md`:
  - fresh binaries with `tcl_probe.py --require-fresh`, and the pinned Tcl 8.4–9.1
  - regression first, fix in the smallest shared owner
  - `make rust-check` and `make prep-pr` before a PR
  - one PR per issue or owner
- Merge when CI is green and review is clean, if you are allowed to. Otherwise mark the PR READY TO MERGE. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first. An unmarked fix that is ready merges too, so that 2.2.8 includes it. During a steward RC freeze, hold merges of unmarked items.
- Before you stop, push everything, set `State`, and write a handoff in your section.

Work in both runtimes, TclVM (`rust/tcl-vm`) and the standalone runtime (`runtime/rust`). Compare against all pinned C Tcl releases, and keep `cargo xtask command-backing --check` honest.

**(2.2.8) additions, 23 December (maintainer): every known miscompile is fixed before the release.** From #3385 on, a new one is (2.2.8) only if it affects ordinary code or v2.2.7 does not have it. Do these before the scope below: #3162, #3132, #3159, #3131, #3161, #3163, then recheck #3160. After those: #3296, #3297, and the open (2.2.8) store and loop issues that name chunk 11 on the board.

Scope (in order)
1. (2.2.8) #3026 (C233, C236): implement `array startsearch` and its relatives, and `array statistics`, in both runtimes. All eight references finish the search, reject the retired handle and report 2 entries in 4 buckets. Controls: `notes/2936/controls/array-search-members.tcl` and `array-statistics.tcl`.
2. #3013 (C150, C151, C169, C190, C232): match qualified and linked variable cell behaviour, including the 8.x global alternate path, self-upvar, trace-created undefined variables, array-element upvar and stale upvar targets.
3. #3008 (C95–C97, C104–C108, C122, C171, C230): match runtime script and frame introspection and error metadata, including `info script`, `info frame` and default-unknown resolution.
4. #2545 VM rows and C172:
   - C181: the `info locals` order.
   - C184: the `::tcl::array` implementations.
   - C185: the ambiguous-prefix array ensemble.
   - C172: `array for` runs on 8.6, and the VM registers `::tcl::array::for` and `::tcl::string::insert` on every release.
5. If chunk 03 hands you the TclVM half of #2952 (C217), take it here.

Boundaries
- You own the variable, array, info and frame modules of both runtimes.
- Use the S4 variable-miss classification owner and never re-derive it.
- Chunks 10 and 12 share these crates, so list exact modules under `Touching`.

Done when #3026 is verified complete on merged `rust` and the rest are done or handed off.
````

## 12 Runtimes: values, strings, numbers, encoding and regex

````text
You are the agent for chunk 12 (Runtimes: values, strings, numbers, encoding and regex) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 12` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. If the section has a check-in from the last 6 hours, stop and tell your operator.

You may push to your own work branches, to your own section of `coord/whiteboard`, and to the audit branch for your receipts and JSON entries. You may open PRs into `rust` for this chunk's issues and post evidence comments on them. Never push to `rust` or to another agent's branch.

Rules
- Sync with `rust` whenever you start an issue or area. Branch from a fresh `origin/rust`, or merge it into a branch you have already pushed. Read what landed in your paths, check the other sections' `Touching` lists, and record the SHA.
- Push WIP to your branch at least once an hour, after each passing step, before long builds or replays, and before you stop. Anything unpushed is lost when the session ends.
- Read the board when you start an issue, before each PR, after each merge and at least once an hour. Answer questions addressed to 12. Ask as `Q12.n @target` and answer as `A12.n re Q..`, both in your own section, which is the only one you edit.
- Record each branch, PR, CI and review state, merge SHA, replay and `Touching` entry in your section as it happens.
- Evidence and PRs follow `AGENTS.md` and `CONTINUE.md`:
  - fresh binaries with `tcl_probe.py --require-fresh`, and the pinned Tcl 8.4–9.1
  - regression first, fix in the smallest shared owner
  - `make rust-check` and `make prep-pr` before a PR
  - one PR per issue or owner
- Merge when CI is green and review is clean, if you are allowed to. Otherwise mark the PR READY TO MERGE. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first. An unmarked fix that is ready merges too, so that 2.2.8 includes it. During a steward RC freeze, hold merges of unmarked items.
- Before you stop, push everything, set `State`, and write a handoff in your section.

Work in both runtimes, TclVM (`rust/tcl-vm`) and the standalone runtime (`runtime/rust`), with `tcl-cmd-core` and `tcl-regex`. Compare against all pinned C Tcl releases.

Scope (in order)
1. (2.2.8) #2177 (C22, C58, C63, C64): the release-specific regexp and regsub `-start` grammar, literal against full-range comparison, past-end empty matches, scalar offsets on Tcl 8 and `case` on 8.4–8.6. See `notes/2177/compare-review/README.md` and `notes/release-2.2.8/engine-reference/2177`.
2. #2933 C167: compiled `incr` reads its increment as a 64-bit integer before it reads the variable. Then C55: compiled `string repeat` bypasses the shared value-size and count checks.
3. #3000 (C36, C56, C57, C66, C67, C165): match string command value representation across releases.
4. #2999 (C35, C156): release-sensitive `binary format`, including 8.4–8.6 float clamping.
5. #3004 (C54, C159): substitution completion with break and continue, and expression result spelling.
6. #3011 (C144, C145): `tcl_precision`, and `foreach` list conversion, in `runtime/rust`.
7. #2997 (C28, C94, C183, C205, C206, C207): encoding names, the `identity` encoding, source text surrogates, and channel input and output encoding. Do #2129 with it: script encoding is a release-dependent model, and the issue is still partly fixed.
8. #3016 (C182): the Tcl 8.4/8.5 regex `\x` escape grammar.
9. #2998 (C29, C30): recheck the remaining upstream TclVM suite failures by release.

Boundaries
- Use the shared owners for numbers (S1 `NumberRead`), character units (S2) and escapes. Never re-derive them.
- If C160 from #3014 is handed to you, fix the wording in `tcl-vm`.
- Chunks 10 and 11 share these crates, so list exact modules under `Touching`.

Done when #2177 is verified complete on merged `rust`, or deferred with the steward's agreement, and the rest are done or handed off.
````

## 13 Bytecode and codegen parity

````text
You are the agent for chunk 13 (Bytecode and codegen parity) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 13` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. If the section has a check-in from the last 6 hours, stop and tell your operator.

You may push to your own work branches, to your own section of `coord/whiteboard`, and to the audit branch for your receipts and JSON entries. You may open PRs into `rust` for this chunk's issues and post evidence comments on them. Never push to `rust` or to another agent's branch.

Rules
- Sync with `rust` whenever you start an issue or area. Branch from a fresh `origin/rust`, or merge it into a branch you have already pushed. Read what landed in your paths, check the other sections' `Touching` lists, and record the SHA.
- Push WIP to your branch at least once an hour, after each passing step, before long builds or replays, and before you stop. Anything unpushed is lost when the session ends.
- Read the board when you start an issue, before each PR, after each merge and at least once an hour. Answer questions addressed to 13. Ask as `Q13.n @target` and answer as `A13.n re Q..`, both in your own section, which is the only one you edit.
- Record each branch, PR, CI and review state, merge SHA, replay and `Touching` entry in your section as it happens.
- Evidence and PRs follow `AGENTS.md` and `CONTINUE.md`:
  - fresh binaries with `tcl_probe.py --require-fresh`, and the pinned Tcl 8.4–9.1
  - regression first, fix in the smallest shared owner
  - `make rust-check` and `make prep-pr` before a PR
  - one PR per issue or owner
- Merge when CI is green and review is clean, if you are allowed to. Otherwise mark the PR READY TO MERGE. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first. An unmarked fix that is ready merges too, so that 2.2.8 includes it. During a steward RC freeze, hold merges of unmarked items.
- Before you stop, push everything, set `State`, and write a handoff in your section.

Use the `bytecode-compare` skill against the pinned tclsh disassembly for 8.4–9.1.

**(2.2.8) additions, 23 December (maintainer): every known miscompile is fixed before the release.** From #3385 on, a new one is (2.2.8) only if it affects ordinary code or v2.2.7 does not have it. The scope below is done. Do the open (2.2.8) issues that name chunk 13 on the board: TclVM compiles these wrongly on 8.4 to 9.1: `catch {break}` and `catch {continue}` leave the loop, `catch {return $x} e` stores the text `$x`, a braced word given to `append`, `lappend`, `lset` or `dict set` is substituted, and `append` keeps `\n` as two characters. Agree shared runtime files with chunk 11.

Scope (in order)
1. #3009 (C26, C126, C127, C129, C130, C131, C133, C166): recheck bytecode layout, command markers and replay against C Tcl:
   - narrow operands in the 9.1 CLI disassembly
   - jumps that skip nops in 9.1
   - the empty `for` next clause
   - logging of a folded `return [expr {1/0}]`
   - label numbering that is not deterministic
   - startCommand markers in 8.6+ procedure bodies
   - nested marker replay
2. #2958 (C216, C37, C128, C132): match catch and list specialisation in value and statement positions, and use `exprStk` for unbraced `[expr $x+1]`. Draft context: `notes/2207/group8/draft.diff`.
3. #2545 (C24, C25): compiled `array for` under the 8.5 and 8.6 profiles, and lost nested error context in list expansion.
4. #2984 (C89 and P51): compiled `try` accepts malformed handler variable lists and runs the body before it fails. Fix the correctness first (`patches/c89`), then the repeated parsing.
5. #2544 is blocked on a design decision, so do not start it. If you have options, post them as `Q13.n @maintainer`.

Boundaries
- You own `tcl-bytecode`, codegen and `tcl dis`.
- The VM runtime rows of #2545 (C181, C184, C185) belong to chunk 11.

Done when each item is verified complete on merged `rust` or handed off.
````

## 14 Parser consumers and small diagnostics

````text
You are the agent for chunk 14 (Parser consumers and small diagnostics) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 14` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. If the section has a check-in from the last 6 hours, stop and tell your operator.

You may push to your own work branches, to your own section of `coord/whiteboard`, and to the audit branch for your receipts and JSON entries. You may open PRs into `rust` for this chunk's issues and post evidence comments on them. Never push to `rust` or to another agent's branch.

Rules
- Sync with `rust` whenever you start an issue or area. Branch from a fresh `origin/rust`, or merge it into a branch you have already pushed. Read what landed in your paths, check the other sections' `Touching` lists, and record the SHA.
- Push WIP to your branch at least once an hour, after each passing step, before long builds or replays, and before you stop. Anything unpushed is lost when the session ends.
- Read the board when you start an issue, before each PR, after each merge and at least once an hour. Answer questions addressed to 14. Ask as `Q14.n @target` and answer as `A14.n re Q..`, both in your own section, which is the only one you edit.
- Record each branch, PR, CI and review state, merge SHA, replay and `Touching` entry in your section as it happens.
- Evidence and PRs follow `AGENTS.md` and `CONTINUE.md`:
  - fresh binaries with `tcl_probe.py --require-fresh`, and the pinned Tcl 8.4–9.1
  - regression first, fix in the smallest shared owner
  - `make rust-check` and `make prep-pr` before a PR
  - one PR per issue or owner
- Merge when CI is green and review is clean, if you are allowed to. Otherwise mark the PR READY TO MERGE. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first. An unmarked fix that is ready merges too, so that 2.2.8 includes it. During a steward RC freeze, hold merges of unmarked items.
- Before you stop, push everything, set `State`, and write a handoff in your section.

**(2.2.8) additions, 23 December (maintainer): every known miscompile is fixed before the release.** From #3385 on, a new one is (2.2.8) only if it affects ordinary code or v2.2.7 does not have it. The scope below is done. Do the open (2.2.8) issues that name chunk 14 on the board: `tcl minify --aggressive` shortens options that do not accept a short form (`return -code`, `puts -nonewline`, `unset -nocomplain`), `--compact` renames a local that a body in a variable or a computed name reads, and invalid input becomes different code. #3164 is related. Chunk 04 owns the expression renderer.

Scope (in order)
1. #2996 (C23, C135, C136, C176): keep bare and braced variable scanning consistent across parser consumers through the shared `tcl-syntax` name scanner:
   - C23: a non-ASCII prefix on Tcl 8.4.
   - C135: compact expr minify.
   - C136: the expression lexer.
   - C176: TclVM `${name}(`. That fix lands in `tcl-vm`, so tell chunks 10–12.
2. #3010 (C141, C149, C179): iRules.
   - C141: cross-event flow misses reads in a branch condition.
   - C149: O124 removes a procedure that is still reached by `call` inside a command substitution.
   - C179: `! [HTTP::uri] contains` precedence.
   Put BIG-IP questions in `evidence/bigip/questions/` on `bigip-21-question-answers`. Never answer them from memory.
3. C154 and C155 (#2954, W230 interval):
   - C154: a braced literal is read as a substitution.
   - C155: an earlier word's write in the same command is ignored.
4. C2: T100 repeats #2555 as a pipeline warning.
5. C140 and C180 (W105 on unbraced bodies, investigating): check whether PR #2889 fixed them, then close them or reproduce them.

Boundaries
- You own the shared name scanner consumers, the `tcl-irules` and BIG-IP diagnostics, the W230 interval checker and the T100 pipeline.
- #2711–#2729 belong to another chat, so do not touch iRules lint features.

Done when each item is verified complete on merged `rust` or handed off.
````

## 15 Test infrastructure and tooling

````text
You are the agent for chunk 15 (Test infrastructure and tooling) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 15` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. If the section has a check-in from the last 6 hours, stop and tell your operator.

You may push to your own work branches, to your own section of `coord/whiteboard`, and to the audit branch for your receipts and JSON entries. You may open PRs into `rust` for this chunk's issues and post evidence comments on them. Never push to `rust` or to another agent's branch.

Rules
- Sync with `rust` whenever you start an issue or area. Branch from a fresh `origin/rust`, or merge it into a branch you have already pushed. Read what landed in your paths, check the other sections' `Touching` lists, and record the SHA.
- Push WIP to your branch at least once an hour, after each passing step, before long builds or replays, and before you stop. Anything unpushed is lost when the session ends.
- Read the board when you start an issue, before each PR, after each merge and at least once an hour. Answer questions addressed to 15. Ask as `Q15.n @target` and answer as `A15.n re Q..`, both in your own section, which is the only one you edit.
- Record each branch, PR, CI and review state, merge SHA, replay and `Touching` entry in your section as it happens.
- Evidence and PRs follow `AGENTS.md` and `CONTINUE.md`:
  - fresh binaries with `tcl_probe.py --require-fresh`, and the pinned Tcl 8.4–9.1
  - regression first, fix in the smallest shared owner
  - `make rust-check` and `make prep-pr` before a PR
  - one PR per issue or owner
- Merge when CI is green and review is clean, if you are allowed to. Otherwise mark the PR READY TO MERGE. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first. An unmarked fix that is ready merges too, so that 2.2.8 includes it. During a steward RC freeze, hold merges of unmarked items.
- Before you stop, push everything, set `State`, and write a handoff in your section.

Scope (in order). This chunk helps every other chunk, so post each landed fix under your `Merged & replayed`, and ask the steward to broadcast the ones that change how others test.
1. C86 (#2593): external autoload index paths can bypass issue-report path redaction. Treat it as privacy and fix it first.
2. #2995 (C17, C189) with #2547: isolate pack and editor test state from the real user profile.
   - C17: the default test pack cache writes into the user cache.
   - C189: the VS Code extension tests write the developer's real global `config.ini`, which changes `tcl opt`'s default profile.
3. #3015 (C161): make the cross-version runtime oracle tests independent of locale.
4. #2977 (P37): the differential backend reports a timeout when a healthy child fills its output pipe. Drain the output before you wait (`patches/p37`).
5. #2295: the e2e `workspace_sy…` test is flaky under load.
6. #2976 (P35, P36): Cargo smoke selection parses and compiles the same sources more than once (`patches/p35`, `patches/p36`).
7. #2991 (P67): the debug `tcl` binary is twice as large and about four times slower after workspace test builds. Explain it, and fix it if it is cheap.
8. C139 and C191: the tcl-spectcl cache and pack-loading tests fail in the full lib run (PR #2830). C170: the yanked serde fails `cargo-deny`. Recheck each, then close it or fix it.
9. In a cloud session on 2026-12-16, the session-start hook failed to download Tcllib 2.0 from codeload.github.com (`tmp/session-start.log`). Chunks 01 and 09 need Tcllib. See whether the hook can fail more usefully or use a pinned mirror. Never skip its checksum.

Boundaries
- You own the test harnesses, `xtask` smoke selection, the differential backend runner and `.claude/hooks`.
- Do not change product semantics. CI workflow changes follow `docs/design/contracts/test-tiers-and-ci-gates.md`.

Done when C86 and #2995 are verified complete on merged `rust` and the rest are done or handed off.
````

## 16 Performance: runtimes and tooling

````text
You are the agent for chunk 16 (Performance: runtimes and tooling) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 16` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. If the section has a check-in from the last 6 hours, stop and tell your operator.

You may push to your own work branches, to your own section of `coord/whiteboard`, and to the audit branch for your receipts and JSON entries. You may open PRs into `rust` for this chunk's issues and post evidence comments on them. Never push to `rust` or to another agent's branch.

Rules
- Sync with `rust` whenever you start an issue or area. Branch from a fresh `origin/rust`, or merge it into a branch you have already pushed. Read what landed in your paths, check the other sections' `Touching` lists, and record the SHA.
- Push WIP to your branch at least once an hour, after each passing step, before long builds or replays, and before you stop. Anything unpushed is lost when the session ends.
- Read the board when you start an issue, before each PR, after each merge and at least once an hour. Answer questions addressed to 16. Ask as `Q16.n @target` and answer as `A16.n re Q..`, both in your own section, which is the only one you edit.
- Record each branch, PR, CI and review state, merge SHA, replay and `Touching` entry in your section as it happens.
- Evidence and PRs follow `AGENTS.md` and `CONTINUE.md`:
  - fresh binaries with `tcl_probe.py --require-fresh`, and the pinned Tcl 8.4–9.1
  - regression first, fix in the smallest shared owner
  - `make rust-check` and `make prep-pr` before a PR
  - one PR per issue or owner
- Merge when CI is green and review is clean, if you are allowed to. Otherwise mark the PR READY TO MERGE. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first. An unmarked fix that is ready merges too, so that 2.2.8 includes it. During a steward RC freeze, hold merges of unmarked items.
- Before you stop, push everything, set `State`, and write a handoff in your section.

Measure first. For each issue:
- Record a reproducible benchmark on fresh `rust`: paired, alternating runs pinned to one CPU, with medians and ranges, as in P10.
- Keep the output byte-identical.
- Land a change only with a before and after on the same machine and its correctness controls.
- Record the numbers on the issue and in `notes/<issue>/`.

Scope (in order)
1. #2948 (P21): `string index` materialises the whole character-unit vector.
2. #2949 (P22): `string first` and `string last` compare by sliding over full character vectors.
3. #2951 (P58): standalone source frames recount the script prefix for each command.
4. #2973 (P32, P41): the ARE engine recompiles its regexp scan plan for each match, and the legacy conversion copies subject bytes.
5. #2974 (P33, P49): package version selection reparses requirements and scans every version.
6. #2980 (P45): a fresh VM namespace revisits its ancestor prefixes.
7. #2983 (P50): channel-write arity cooks every argument.
8. #2978 (P38): SCF load spends most of its time compiling source.

Boundaries
- Chunks 10–12 edit the same runtime modules for correctness, and their fixes come first.
- Before you change a module, check their `Touching` lines and post a question to them. Rebase on their merges.
- Use the S2 character-unit owner for string work.

Done when each issue has a recorded measurement, and is either fixed and verified on merged `rust` or marked performance ok or deferred with the numbers.
````

## 17 Performance: analyser and LSP, gated

````text
You are the agent for chunk 17 (Performance: analyser and LSP, gated) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 17` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. If the section has a check-in from the last 6 hours, stop and tell your operator.

You may push to your own work branches, to your own section of `coord/whiteboard`, and to the audit branch for your receipts and JSON entries. You may open PRs into `rust` for this chunk's issues and post evidence comments on them. Never push to `rust` or to another agent's branch.

Rules
- Sync with `rust` whenever you start an issue or area. Branch from a fresh `origin/rust`, or merge it into a branch you have already pushed. Read what landed in your paths, check the other sections' `Touching` lists, and record the SHA.
- Push WIP to your branch at least once an hour, after each passing step, before long builds or replays, and before you stop. Anything unpushed is lost when the session ends.
- Read the board when you start an issue, before each PR, after each merge and at least once an hour. Answer questions addressed to 17. Ask as `Q17.n @target` and answer as `A17.n re Q..`, both in your own section, which is the only one you edit.
- Record each branch, PR, CI and review state, merge SHA, replay and `Touching` entry in your section as it happens.
- Evidence and PRs follow `AGENTS.md` and `CONTINUE.md`:
  - fresh binaries with `tcl_probe.py --require-fresh`, and the pinned Tcl 8.4–9.1
  - regression first, fix in the smallest shared owner
  - `make rust-check` and `make prep-pr` before a PR
  - one PR per issue or owner
- Merge when CI is green and review is clean, if you are allowed to. Otherwise mark the PR READY TO MERGE. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first. An unmarked fix that is ready merges too, so that 2.2.8 includes it. During a steward RC freeze, hold merges of unmarked items.
- Before you stop, push everything, set `State`, and write a handoff in your section.

This chunk is gated. Correctness chunks are changing the same code, so:
- Phase 1 starts now and is measurement only.
- Phase 2 starts per area, only after the owning chunk posts `quiet: <area>` in its section, or the steward lifts the gate.

Phase 1: for every issue below, record a reproducible benchmark on fresh `rust`:
- Use paired, alternating runs pinned to one CPU, with medians and ranges.
- Attribute the time to a stage.
- Show the output is byte-identical between products.
- Post the numbers on the issue and in `notes/<issue>/`.

Phase 2: fix in the shared owner and reuse existing facts. Every change needs a before and after on the same machine, and its correctness controls.

Issues and the owners to wait for
- Chunks 01 and 02: #2961 (P1, P5, P10, P14: multi-file CLI diagnostics), #2963 (P6, P18), #2962 (P4, P17) and #2975 (P34, P60).
- Chunks 03 and 04: #2969 (P16, P23, P24, P27: minifier compaction), #2970 (P19: O122), #2979 (P39, C59), #2989 (P63) and #2988 (P62, BPF). Also taint: #2243 (P31, shadowed builtins rebuilt per function) and P2 (sink checks revisit word structure per tainted variable; file an issue for P2 if a search finds none).
- Chunk 06: #2966 (P12, P68) and #2967 (P13), both TclOO, and #2965 (P9, property sets). Chunk 07: #2964 (P7, ensembles).
- Chunk 08: #2982 (P47, P48, P54) and #2986 (P55, P56, P59), both completion. Also #2968 (P15, P52, code actions), #2971 (P25), #2981 (P46) and #2987 (P61).
- Chunk 13: #2950 (P29, P30, strict parse during command-at-a-time compilation).
- Steward decides: #2972 (P28, P40), #2985 (P53), #2543 (memory growth, P3 pack caches), #2546 (P20, pack reload churn), #2456 (4 s `tcl diag`), and C175 (#2940, thread workers hold no pack facts).

Done when every issue has a recorded Phase 1 measurement, and each one cleared by Phase 2 is fixed and verified on merged `rust` or marked performance ok or deferred with the numbers.
````

## 18 BIG-IP extraction

````text
You are the agent for chunk 18 (BIG-IP extraction) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 18` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. If the section has a check-in from the last 6 hours, stop and tell your operator.

You may push to your own work branches, to your own section of `coord/whiteboard`, and to the audit branch for your receipts and JSON entries. You may open PRs into `rust` for this chunk's issues and post evidence comments on them. Never push to `rust` or to another agent's branch.

Rules
- Sync with `rust` whenever you start an issue or area. Branch from a fresh `origin/rust`, or merge it into a branch you have already pushed. Read what landed in your paths, check the other sections' `Touching` lists, and record the SHA.
- Push WIP to your branch at least once an hour, after each passing step, before long builds or replays, and before you stop. Anything unpushed is lost when the session ends.
- Read the board when you start an issue, before each PR, after each merge and at least once an hour. Answer questions addressed to 18. Ask as `Q18.n @target` and answer as `A18.n re Q..`, both in your own section, which is the only one you edit.
- Record each branch, PR, CI and review state, merge SHA, replay and `Touching` entry in your section as it happens.
- Evidence and PRs follow `AGENTS.md` and `CONTINUE.md`:
  - fresh binaries with `tcl_probe.py --require-fresh`, and the pinned Tcl 8.4–9.1
  - regression first, fix in the smallest shared owner
  - `make rust-check` and `make prep-pr` before a PR
  - one PR per issue or owner
- Merge when CI is green and review is clean, if you are allowed to. Otherwise mark the PR READY TO MERGE. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first. An unmarked fix that is ready merges too, so that 2.2.8 includes it. During a steward RC freeze, hold merges of unmarked items.
- Before you stop, push everything, set `State`, and write a handoff in your section.

**Merge hold: #3090 does not merge until the maintainer has released 2.2.8 and the steward posts clearance.** It removes `f5-query` from this repository's builds and about 176,000 lines, so merging it earlier would change the release payload and void the RC checks. Preparing it, pushing it and running CI now is fine.

You continue PR #3090 on `claude/peaceful-goodall-y9r0w0`. Merge `origin/rust` into it and never rewrite it. It completes draft #3023 on current `rust` without that draft's stacked base, `codex/bigip-language-bindings`. If the session that last pushed #3090 on 21 December is still running, it should take this chunk: check with your operator before pushing.

You also need push access to `bitwisecook/f5q-rs`, `bigip-conf-rs`, `bigip-control-rs` and `bigip-report`. Tell your operator at the start if any is missing. Work there on branches and PRs under each repository's own rules. Ask the operator before you create a tag, publish a release or change repository settings.

**#3231 waits for `bigip-control-rs` to be complete (maintainer, 22 December).** Do not start it before then. `f5-query fetch` and `push` over REST are refused on `rust` and worked in v2.2.7; 2.2.8 ships with that known defect. When the library is complete, fix it with the library's new API as part of the carry-over in item 2, wherever `f5-query` then lives.
- `push` needs write access only. `pull` and other reads should stay read-only.
- `fetch` needs a passphrase in that library (Q00.40, decided by the maintainer): `fetch --format scf` (the default) generates a random one-time passphrase, uses it to decrypt the download and never prints, logs or stores it. `--format ucs` and `both` keep the archive, so they need a passphrase from the user through the CLI's existing passphrase convention, and fail with a clear message under `--no-prompt` when there is none. Document that the archive stays on the device, as in v2.2.7, and that nobody can open the copy a generated passphrase leaves.
- Write fail-first tests against a local mock HTTPS server for `fetch` (auto and `rest`), `push`, `push --create` and `pull`. No existing test covers them. State in the PR that no real device was used, unless one was.
- Replay from a clean build and record it on #3231.

Scope for #3090 (in order)
1. Merge current `rust` into #3090. At `1f5eb3ea6` it was 541 commits behind and conflicted. Before you accept a deletion, read what `rust` changed in that file since the merge base and record where the change now lives. Regenerate lockfiles and generated documents; do not hand-merge them.
2. Carry over the `rust` changes that the companions lack:
   - `rust/f5-cli` device access (#3041 `a1e80d867`, #3211 `05da2fa2d`). The rule, from the maintainer: **`bigip-control-rs` owns how a device is read and changed, and every consumer (f5q and the others) offers every interface the library provides**, with no transport logic or restrictions of its own. UCS over REST is kept. Neither tree does this today: `rust` returns `MutationDisabled` from `via_rest`, and `f5q-rs` main (`a2860d3`) calls `collect_ucs` against the `bigip-deps-v1` library, whose REST client refuses every write. Shipped v2.2.7 could fetch a UCS and push objects over REST, so treat its behaviour as the floor.
   - Target the library's current API, not the old one. `bigip-control-rs` main was rearchitected on 21-22 December and has its own `WHITEBOARD.md`: `collect_ucs` is gone, and `RestDriver::save_encrypted_ucs` is the REST UCS save, so a passphrase is needed. Its LAB-19 check of encrypted UCS creation on a real device was still open on 22 December. Agree the pin with that repository's owner, and do not work around a missing interface in a consumer: ask for it in the library.
   - The iApp variable scan that uses `tcl_lexer::var_ref_extent`, with its test `braced_element_reads_its_array` (`rust/tcl-bigip/src/apl/iapp_vars.rs`). `bigip-conf-rs` predates it. The PR says that porting it needs a new tcl-lsp tag for the companions to pin.
   - Check the other deleted crates the same way and list the result in your section, including "none".
3. Reconcile the pins. `rust` pins `bigip-archive-rs` and `bigip-conf-tree-rs` at `bigip-connections-v1` and `bigip-control-rs` at a commit; #3090 pins `v0.1.1`, `bigip-tree-v1` and `bigip-deps-v1`. The final `bigip-control-rs` pin is a post-rearchitecture release, so expect to port the consumers to its API. Keep one set of Tcl crates and one configuration tree in every build. Do not move a pin backwards without a recorded reason.
4. Check the paths users meet:
   - `scripts/install/install.sh` installs `f5` from the f5q-rs release and rejects a tampered binary.
   - The language server's Rename Partition, the MCP flow and iRule-test tools, and the VS Code profiler still work.
   - The old Pages URLs redirect to a live report. `https://bitwisecook.github.io/bigip-report/` returned 404 on 22 December, and enabling Pages there is the maintainer's step.
5. Get both local gates, full CI and a clean exact-head review on #3090. Its head `ea0ad2777` had no check runs. Then set READY TO MERGE, held.
6. After the merge: replay from a clean build of merged `rust`, and ask the maintainer to close #3023 as superseded.

Boundaries
- Tcl, iRules and iApps language support, `f5-xc` and the BIG-IP editor integration stay in this repository.
- #2787 (draft) stays with the maintainer. Do not start it.
- Other chunks are merging to `rust` for 2.2.8. Do not ask them to wait for you: re-sync after their merges, especially `Cargo.lock`, `docs/generated/registry-axes.md` and `scripts/dev/*-package-paths.txt`.
- `bitwisecook/bigip-catalog` is private. Do not copy its contents or discovery captures into a public repository, issue or PR.

Done when #3231 is fixed and replayed, #3090 is merged and replayed after the 2.2.8 release, #3023 is closed, and every carried-over change is recorded with its new home.
````
