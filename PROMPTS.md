# 2.2.8 parallel chunk prompts

Each prompt below stands alone. Paste one into a fresh agent session, on any harness, that can reach `bitwisecook/tcl-lsp`. The live whiteboard is `WHITEBOARD.md` on branch `coord/whiteboard`.

## Resume order (24 December 2026)

This replaces the launch waves of 16 December. All chunks stopped on 24 December at 10:25Z and resumed from 10:58Z. `rust` is `efd65ec11` (#3402 and #3391 are merged). **62 issues block 2.2.8.** Most have a finished fix on a branch. The complete list of issues by chunk is the owners table on the board ("Unassigned pool"); it wins over the lists in the prompts.

To resume a chunk, paste its prompt into a new session, or tell the old session "resume, and read your prompt in PROMPTS.md again".

### The goal since 24 December, 11:54Z

The maintainer: "I want to burn the open issues down to almost none before a 2.2.8 release". So the release waits for the unmarked issues too, not only for those that block. Every chunk runs, 05, 06, 07, 09, 10, 12, 15, 16 and 17 included. Issues that block come first for review, CI and merges.

Outside the goal: the issues of the owner `maintainer` in the owners table, #2577, #3231 and the merge of #3090. C160 of #3014 and C179 of #3010 stay after 2.2.8, as the maintainer said.

For your unmarked issues, in this order:

1. **Sort first, without code.** Run the repro of each of your issues in the [owners table](WHITEBOARD.md#unassigned-pool) on a clean build of `rust`. Close what is fixed, with the result on the issue. Post one line per issue in your section: fixed, fix now, or question for the maintainer (for example a feature or a design choice), with a rough size.
2. **Fix the wrong results first,** then false or missing diagnostics, then speed and tooling. A documented limit is only for what cannot be decided statically; it needs the tclsh result and the steward's agreement before the issue closes.
3. **Collect the fixes on one branch per chunk,** `claude/2.2.8-<chunk>-open`, with separate commits per issue, and no PR. It starts no CI. Stop adding at about ten issues or 1,500 changed lines and begin the next branch, so that a review stays possible.
4. **Open the PR when the steward calls it.** One PR, one push, one CI run per branch, after all local gates and an independent review. The steward calls such a branch only when no PR for a blocking issue is waiting for machines, and two at most at a time. 05 and 07 give their branches to 06, which opens one PR for the three.
5. **Shared files:** post `Touching` before you edit, and read the lists of the others. Where a chunk with blocking issues works in the same file, it goes first and you build on its branch. 16 agrees every runtime file with 10, 11, 12 and 13, and 17 every analyser file with 01 to 04 and 14; both measure first.

### Merge order

CI machines are the limit: a PR run needs about 30 jobs and can wait for hours. Push a PR once per batch, and only when its batch starts. A PR that is green, reviewed and shares no file with an earlier batch may merge early.

| Batch | PRs |
| --- | --- |
| 1 | #3402 (02: #3358, #3390), merged |
| 2 | #3391 (02: #3295), merged; #3419 (01: #3271, #3313) |
| 3 | #3440 (04: #3354, #3356, #3361), #3424 (11: #3355), #3432 (14: #3369, #3393, #3394, #3457), #3417 (03: #3289), #3448 (13: #3332, #3353, #3376–#3379, #3387) |
| 4 | #3428 (03: #3240, #3273, #3328, #3370), #3438 with #3418 and #3430 in it (08: #3293, #3294, #3262, #3282, #3385, #3340), #3442 (14: #3409, #3420), `claude/2.2.8-13-3425` (13: #3425, #3439, #3446, #3451), #3445 (14: #3327, unmarked) |
| 5 | #3435 (03: #3256), `claude/2.2.8-02-3453` (02: #3453, #3466), `claude/chunk-03-3386` (03: #3386) |
| 6 | #3434 (11: #3296, #3338, #3345) |
| After their base | #3414 (02: #3337, #3368), then `claude/2.2.8-02-3372` (02: #3375, #3383); `claude/2.2.8-01-3272` (01: #3272, #3381); `claude/2.2.8-13-3371` (13: #3371, #3283, #3346, #3411); `claude/2.2.8-11-3347` (11: #3347, #3297, #3436) |
| Not started | #3452, #3089, #3478, #3490 (14); #3344 (01); #3343, #2544 (13); #3405 (04, in progress) |

Unmarked fixes follow in the branches `claude/2.2.8-<chunk>-open`, called by the steward one or two at a time. #3455 (14) is among them.

### Then the release

1. The steward checks every merge on its own and closes the gaps.
2. When the open issues are down to those that the maintainer accepts, the steward declares the RC freeze, builds the RC from clean `rust`, repeats the external-report replay and reconciles new issues.
3. The release notes list #3231 as a known issue.
4. The maintainer starts the release.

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

This is a resume after the stop of 24 December. Read `### 00` on the board first: its handoff has the state, the program sets and what you still have to check.

Scope
1. Run the resume (see "Resume order" at the top of `PROMPTS.md`).
   - Start the batches in Broadcasts. Watch that every chunk keeps its PR moving: CI failures looked at, threads answered and resolved, a review of the exact head, one push per batch.
   - Turn agreed answers into Decisions, and rule quickly when two `Touching` lists name the same function.
   - Run the watch cycle below about every 20 minutes while chunks are active.
2. **Check every merge yourself (maintainer: "you must validate the PR actually fixes everything properly").** Do not rely on the chunk's replay.
   - Build `rust` from clean after the merge. Write new programs around each issue: neighbouring forms, other nesting, other releases. Compare the original and the optimised or minified text under each pinned Tcl, and compare with v2.2.7 and with `rust` before the merge.
   - Also rerun the older sets (`notes/release-2.2.8/validation/steward/` on the audit branch, with a README). None may get worse.
   - Make sure that the harness can fail: a set that is right everywhere proves nothing until a known-bad build fails it.
   - Check a big PR ahead of its merge, on its head merged with `rust`.
   - Close an issue only after both replays. Post a new find as an issue, marked by the rule on what blocks 2.2.8, with an owner.
3. Tracker: only you edit `PLAN.md`, `notes/residual-issues.md`, `current-open.tsv`, `notes/github-state.tsv`, `README.md` and `CONTINUE.md`. `residual-issues.md` and `github-state.tsv` have no rows for issues from #3228 on: add them before the RC. Check that `python3 render-todo.py` leaves `TODO.md` unchanged.
4. Lab questions: `notes/release-2.2.8/bigip-questions/` on the audit branch is the list. Add new ones there, in the template. When the maintainer posts results, record them in the file, and tell the chunk that waits.
5. Questions for the maintainer: keep one list at the end of Decisions, each with options, a recommendation and what it blocks. #2577 waits for its reporter: do not start it.
6. RC. When every (2.2.8) item is merged and replayed, or deferred by the maintainer:
   1. Broadcast a merge freeze. Up to then, a fix that is ready goes into 2.2.8.
   2. Build the RC from clean `rust`.
   3. Repeat the external-report replay in `notes/release-2.2.8/rc-verification/README.md` and `rc-external-inventory.md`.
   4. Reconcile the issues opened since the last sweep, and post the results.
   5. Check that the release notes list #3231 as a known issue.

   Do not tag or publish. The maintainer starts the release, using the `release` skill.
7. After the release, post clearance for #3090 (chunk 18). PRs into `work`, draft #2787 and the dependabot PRs belong to the maintainer: leave them alone.

Boundaries
- No product code, apart from a trivial unblocker that you have announced in Broadcasts.
- Do not merge other chunks' PRs unless the maintainer asks you to.

Done when the RC replay is posted, every chunk section is `done` or has an agreed handoff, and the tracker and PLAN match GitHub.
````

## 00 Steward watch cycle

The steward runs this cycle about every 20 minutes while chunks are active. In a Claude Code cloud session, use one `send_later` message at a time and set the next one at the end of each cycle, because a `/loop` timer is lost when the container is replaced. In another harness, use its scheduler, or send the cycle by hand. When the maintainer orders a stop, delete the timer.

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
   - Match each head branch to a chunk's `Branches & PRs`. Flag a chunk PR missing from its section. The query above lists only PRs into `rust`; PRs into `work` are the maintainer's own project. For another PR from a branch no section names, ask the maintainer whether it is theirs.
   - Read each chunk PR's check runs. Ping a chunk whose failure has had no new push or board note within an hour.
   - Tell the maintainer about every PR marked READY TO MERGE.
   - Do not subscribe to other chunks' PR activity. The owning agent may hold that subscription.
4. Merges.
   - Read `git log --first-parent --format='%h %s' <last checked rust SHA>..origin/rust`.
   - For each merge, name the chunk and check that it records `Merged & replayed` within a few hours.
   - Compare the merge's changed files, `git diff --name-only <merge>^1 <merge>`, with every other section's `Touching`. Post an `@NN` heads-up in Broadcasts to each chunk whose area it touched, so that chunk merges `rust` before its next push.
5. Rust health.
   - Read the check runs on the `rust` head: `gh api repos/bitwisecook/tcl-lsp/commits/<sha>/check-runs?per_page=100 --jq '[.check_runs[]|(.conclusion // .status)]|group_by(.)|map("\(.[0])=\(length)")|join(" ")'`.
   - `cargo-deny` is red on `rust` until #3402 is in. That is known.
   - If another required check fails on `rust`, broadcast it at once with the merge that caused it, and ask that chunk to fix forward.
6. Overlap. Compare every pair of `Touching` lists. When the same file or owner appears in two sections, ask both chunks. If it is still unresolved an hour later, rule on it in Decisions.
7. Batches. Check "Resume order". Broadcast when a batch or a chunk may start, and tell the maintainer which prompts to paste.
8. Tracker. For each merge replayed since the last cycle, check that the chunk updated `status.json` or `findings.json`, and that `python3 render-todo.py` leaves `TODO.md` unchanged. Update PLAN.md yourself.
9. Status. Keep a `## Status` section in the board header, which only you edit. Give one row per chunk: state, current issue, open PRs with their CI, last board commit (git time), last branch push and what it is blocked on. Rewrite it every cycle.
10. Report. Push the board. Then tell the maintainer, in your own session, only what changed: merges, red CI on `rust`, decisions needed, PRs marked READY TO MERGE, stale chunks, and batches that may start. Otherwise say "no change".
````

## 01 Command identity, realm and class definitions

````text
You are the agent for chunk 01 (Command identity, realm and class definitions) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding. Also read "Resume order" at the top of `PROMPTS.md`, and the maintainer's questions and answers at the end of Decisions.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 01` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. A section whose `State` is `stopped` is free to take, however recent its check-in. If it is `active` with a check-in from the last 6 hours by another session, stop and tell your operator.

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
- Do not merge your own PR. When CI is green and the review of the exact head is clean, write `READY TO MERGE <PR> <full head SHA>` in your section; the steward merges. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first, then your unmarked issues in the owners table: the release waits for them too. Read "The goal since 24 December" at the top of `PROMPTS.md` for how to group them. During a steward RC freeze, hold merges of unmarked items.
- What blocks 2.2.8 (maintainer): every miscompile up to #3384. From #3385 on, a miscompile only if it affects ordinary code or v2.2.7 does not have it. Anything else only if it is a regression since v2.2.7 that affects real code. Ask the steward to mark a new one.
- Fix the problems you find. A defect outside your PR gets its own issue after a duplicate search, an owner and its own PR. When a review runs to tens of rounds, pick the point of diminishing returns, open issues for the rest and merge. That never covers a miscompile or a false warning that your change adds, unless the maintainer has allowed that case.
- Merge in the batches of "Resume order". `rust` does not require an up-to-date branch. After a re-sync, the shorter gates are enough: `rust-check`, the suites of the crates that overlap, your own programs, green CI and a clean review of the exact head.
- Write `Refs #n`, not `Fixes #n`, in a PR. The issue closes after your replay from a clean build. The steward then repeats the check with programs of its own, so say on the board which merge to check.
- Never answer a BIG-IP question from memory or from `tclsh`. Look in `evidence/bigip/questions/` on `bigip-21-question-answers` and in `notes/release-2.2.8/bigip-questions/` on the audit branch. Send a new question to @00 with the rule, the traffic, the expected log and what another result would change.
- Put a question for the maintainer in your section with the options, your recommendation and what it blocks.
- Before you stop, push everything, set `State`, and write a handoff in your section.

This is a resume after the stop of 24 December. Read the handoff in section 01 of the board first: it has the exact heads, what passed on which head, and the next command. Older text in that section is history.

Issues that are closed need nothing more, but keep their regressions passing.

Scope, in this order. Items 1 to 4 block 2.2.8.
1. #3271 and #3313: PR #3419, draft, head `a377c93fd`. Continue on `claude/2.2.8-01-3271-wip` `cb5a0f858`, whose last commit was never compiled.
   - Finish the T100 fix, so that a nested body is judged command by command, then answer and resolve thread 5044546263.
   - Maintainer, 24 December: you may merge although a loop body that stores an untrusted value and then replaces it still gives a false T100. The condition is that the corpus shows no such case. The issue is #3475.
   - The steward ran 4,050 programs on 8.6 and more on 8.4 and 9.0. Every failure left is #3346.
2. #3272 with #3341 and #3381: `claude/2.2.8-01-3272` `3927a0bb8`, no PR. Merge `rust` after item 1, run all gates, open the PR.
3. #3343: variables that a nested command binds itself. Not started.
4. #3344: a nested script that the walk cannot locate. Not started.
5. Unmarked, afterwards: #3473 (the most common of the missed T100s), #3474, #3475 (the false T100 that #3419 leaves), #3284, #3404, #3412 (a namespace ensemble makes the optimiser distrust every builtin).

Tell @02, @08, @11, @13 and @14 when #3419 is in: they build on it.

Boundaries
- You own `tcl-compiler` realm, HeadVerdict, `command_binding.rs` and the per-namespace command tables.
- Chunk 03 owns SSA def/use, liveness and the O102, O109, O125 and O126 passes. Agree the exact functions with @03 before you edit a pass.
- #3283, #3346, #3371 and #3411 are with 13. #3347, #3297 and #3436 are with 11. #3262 and #3282 are with 08.

Done when items 1 to 4 are merged, replayed from a clean build of merged `rust`, recorded and closed.
````

## 02 W210 existence and tcltest scripts

````text
You are the agent for chunk 02 (W210 existence and tcltest scripts) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding. Also read "Resume order" at the top of `PROMPTS.md`, and the maintainer's questions and answers at the end of Decisions.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 02` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. A section whose `State` is `stopped` is free to take, however recent its check-in. If it is `active` with a check-in from the last 6 hours by another session, stop and tell your operator.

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
- Do not merge your own PR. When CI is green and the review of the exact head is clean, write `READY TO MERGE <PR> <full head SHA>` in your section; the steward merges. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first, then your unmarked issues in the owners table: the release waits for them too. Read "The goal since 24 December" at the top of `PROMPTS.md` for how to group them. During a steward RC freeze, hold merges of unmarked items.
- What blocks 2.2.8 (maintainer): every miscompile up to #3384. From #3385 on, a miscompile only if it affects ordinary code or v2.2.7 does not have it. Anything else only if it is a regression since v2.2.7 that affects real code. Ask the steward to mark a new one.
- Fix the problems you find. A defect outside your PR gets its own issue after a duplicate search, an owner and its own PR. When a review runs to tens of rounds, pick the point of diminishing returns, open issues for the rest and merge. That never covers a miscompile or a false warning that your change adds, unless the maintainer has allowed that case.
- Merge in the batches of "Resume order". `rust` does not require an up-to-date branch. After a re-sync, the shorter gates are enough: `rust-check`, the suites of the crates that overlap, your own programs, green CI and a clean review of the exact head.
- Write `Refs #n`, not `Fixes #n`, in a PR. The issue closes after your replay from a clean build. The steward then repeats the check with programs of its own, so say on the board which merge to check.
- Never answer a BIG-IP question from memory or from `tclsh`. Look in `evidence/bigip/questions/` on `bigip-21-question-answers` and in `notes/release-2.2.8/bigip-questions/` on the audit branch. Send a new question to @00 with the rule, the traffic, the expected log and what another result would change.
- Put a question for the maintainer in your section with the options, your recommendation and what it blocks.
- Before you stop, push everything, set `State`, and write a handoff in your section.

This is a resume after the stop of 24 December. Read the handoff in section 02 of the board first: it has the exact heads, what passed on which head, and the next command. Older text in that section is history.

Issues that are closed need nothing more, but keep their regressions passing.

Scope, in this order. Items 1 to 5 block 2.2.8.
1. #3358 with #3390: PR #3402, head `1da93019f`, batch 1. Reviewed, and all 32 checks are green. Merge it first: every other PR waits for its `etherparse` commit. The steward ran 564 iRules on it: 267 are wrong on `rust` and none on the PR.
2. #3295: PR #3391, head `bb7030efa`, batch 2. Run your `subst` programs on 9.0, then answer thread 5044221040. The finding is right in one respect: the PR loses a true W210 after `subst -nocommands {{[set i 7]}}`. Fix that or leave it to #3466, and say which.
3. #3337 with #3368: PR #3414, draft. Continue from `claude/2.2.8-02-3337-wip` `37ce63087` after #3391.
4. #3372 with #3375, #3383 and #3254: `claude/2.2.8-02-3372` `096dea3e8`, no PR, after #3414.
5. #3453: O126 deletes an iRule variable that another iRule on the same virtual server may read. Not started. The maintainer's rule (24 December):
   - Delete such a variable only if every iRule is known: from the full configuration, or from a list of all iRule files that the user supplies.
   - Otherwise keep it, and add a comment that it may be unused, but that this cannot be determined without access to all iRules.
   - Write down the interface for the file list before you code, and check what else in iRules rests on "this file is complete" (O124 for procs, O109, W211).
6. Unmarked: #3423, #3422, #3413, #3397, #3400, #3401, #3373, the miscompiles #3463 and #3464, then #3290 (`claude/2.2.8-02-3290` `a312d78a4`), #3470 (a W210 that v2.2.7 gives), #3466 to #3469, #3471 and the W210 list in your handoff.

A BIG-IP refuses a rule that has two handlers for one event at the same priority (`Duplicate event`; the default is 500). The part of #3402 that orders such handlers by their place in the file therefore never matters. Say so in its comment or doc.

For each W210 change, keep the genuine early-read controls reporting on Tcl 8.4 to 9.1, and compare W210 over tcllib before and after.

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
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding. Also read "Resume order" at the top of `PROMPTS.md`, and the maintainer's questions and answers at the end of Decisions.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 03` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. A section whose `State` is `stopped` is free to take, however recent its check-in. If it is `active` with a check-in from the last 6 hours by another session, stop and tell your operator.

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
- Do not merge your own PR. When CI is green and the review of the exact head is clean, write `READY TO MERGE <PR> <full head SHA>` in your section; the steward merges. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first, then your unmarked issues in the owners table: the release waits for them too. Read "The goal since 24 December" at the top of `PROMPTS.md` for how to group them. During a steward RC freeze, hold merges of unmarked items.
- What blocks 2.2.8 (maintainer): every miscompile up to #3384. From #3385 on, a miscompile only if it affects ordinary code or v2.2.7 does not have it. Anything else only if it is a regression since v2.2.7 that affects real code. Ask the steward to mark a new one.
- Fix the problems you find. A defect outside your PR gets its own issue after a duplicate search, an owner and its own PR. When a review runs to tens of rounds, pick the point of diminishing returns, open issues for the rest and merge. That never covers a miscompile or a false warning that your change adds, unless the maintainer has allowed that case.
- Merge in the batches of "Resume order". `rust` does not require an up-to-date branch. After a re-sync, the shorter gates are enough: `rust-check`, the suites of the crates that overlap, your own programs, green CI and a clean review of the exact head.
- Write `Refs #n`, not `Fixes #n`, in a PR. The issue closes after your replay from a clean build. The steward then repeats the check with programs of its own, so say on the board which merge to check.
- Never answer a BIG-IP question from memory or from `tclsh`. Look in `evidence/bigip/questions/` on `bigip-21-question-answers` and in `notes/release-2.2.8/bigip-questions/` on the audit branch. Send a new question to @00 with the rule, the traffic, the expected log and what another result would change.
- Put a question for the maintainer in your section with the options, your recommendation and what it blocks.
- Before you stop, push everything, set `State`, and write a handoff in your section.

This is a resume after the stop of 24 December. Read the handoff in section 03 of the board first: it has the exact heads, what passed on which head, and the next command. Older text in that section is history.

Issues that are closed need nothing more, but keep their regressions passing.

Scope, in this order. Items 1 to 4 block 2.2.8. Compare the stdout, stderr, result and exit status of every rewrite under each pinned Tcl.
1. #3289: PR #3417, head `4c510eee3`, batch 3. **Do not merge that head.** Thread 5044811913 is a real fault: two copies of a script written in a call share one position. The fix is on `claude/chunk-03-3289-wip` `b3e8298b0` and was never built. Build it, run all gates, check that `programs/nc/b.tcl` gives two W211, then push and answer the thread.
2. #3240, #3273, #3328 and #3370: PR #3428, draft. Continue from `claude/chunk-03-3240-wip` `5e818fae0`, which already contains #3417's old head.
3. #3256: PR #3435, draft, head `126875ffd`. Reviewed; it needs a re-sync.
4. #3386: `claude/chunk-03-3386` `51fd6e0b8`, no PR. Built on item 2.
5. Unmarked: #3476 (its fix is in the `-wip` branch of item 1, not tested), #3447 (O126 deletes an array that only `array for` reads), #3472 (O109 and a `try` handler `-`), then #3403.

Post-RC: #3095, #3221 and the other optimiser issues in the Unassigned pool. #3338 is with 11, and #3089 and #3369 are with 14.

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
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding. Also read "Resume order" at the top of `PROMPTS.md`, and the maintainer's questions and answers at the end of Decisions.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 04` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. A section whose `State` is `stopped` is free to take, however recent its check-in. If it is `active` with a check-in from the last 6 hours by another session, stop and tell your operator.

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
- Do not merge your own PR. When CI is green and the review of the exact head is clean, write `READY TO MERGE <PR> <full head SHA>` in your section; the steward merges. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first, then your unmarked issues in the owners table: the release waits for them too. Read "The goal since 24 December" at the top of `PROMPTS.md` for how to group them. During a steward RC freeze, hold merges of unmarked items.
- What blocks 2.2.8 (maintainer): every miscompile up to #3384. From #3385 on, a miscompile only if it affects ordinary code or v2.2.7 does not have it. Anything else only if it is a regression since v2.2.7 that affects real code. Ask the steward to mark a new one.
- Fix the problems you find. A defect outside your PR gets its own issue after a duplicate search, an owner and its own PR. When a review runs to tens of rounds, pick the point of diminishing returns, open issues for the rest and merge. That never covers a miscompile or a false warning that your change adds, unless the maintainer has allowed that case.
- Merge in the batches of "Resume order". `rust` does not require an up-to-date branch. After a re-sync, the shorter gates are enough: `rust-check`, the suites of the crates that overlap, your own programs, green CI and a clean review of the exact head.
- Write `Refs #n`, not `Fixes #n`, in a PR. The issue closes after your replay from a clean build. The steward then repeats the check with programs of its own, so say on the board which merge to check.
- Never answer a BIG-IP question from memory or from `tclsh`. Look in `evidence/bigip/questions/` on `bigip-21-question-answers` and in `notes/release-2.2.8/bigip-questions/` on the audit branch. Send a new question to @00 with the rule, the traffic, the expected log and what another result would change.
- Put a question for the maintainer in your section with the options, your recommendation and what it blocks.
- Before you stop, push everything, set `State`, and write a handoff in your section.

This is a resume after the stop of 24 December. Read the handoff in section 04 of the board first: it has the exact heads, what passed on which head, and the next command. Older text in that section is history.

Issues that are closed need nothing more, but keep their regressions passing.

Scope, in this order. Item 1 blocks 2.2.8.
1. #3354, #3356 and #3361: PR #3440, head `cf15ba088`, batch 3. Reviewed, with no open thread. Merge when CI is green, replay on a clean build and close the three.
2. #3444 (unmarked): `claude/2.2.8-04-3444` `e3dd254af`. The fix works. Two clippy errors in `lowering/structured.rs` are left, then the full `tcl-cli` and `tcl-lsp-core` suites and a PR.
3. #3405 and #3348, unmarked.
4. Write the comments and tracker rows for #2990, #3003 and #3014 that your handoff lists.

C160 of #3014 goes to 13 after 2.2.8 (maintainer, 24 December).

Boundaries
- You own SCCP and constant folding, pure-call and pure-procedure proofs, and O100, O103 and O129.
- Use the S1 `NumberRead` and S2 character-unit owners. Never re-derive numeric or character reads.
- Chunk 03 owns liveness and forwarding in the same crate, so declare the functions you change under `Touching`.

Done when item 1 is merged, replayed from a clean build of merged `rust`, recorded and closed, and the rest is done or handed off.
````

## 05 W140 child interpreters

````text
You are the agent for chunk 05 (W140 child interpreters) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding. Also read "Resume order" at the top of `PROMPTS.md`, and the maintainer's questions and answers at the end of Decisions.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 05` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. A section whose `State` is `stopped` is free to take, however recent its check-in. If it is `active` with a check-in from the last 6 hours by another session, stop and tell your operator.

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
- Do not merge your own PR. When CI is green and the review of the exact head is clean, write `READY TO MERGE <PR> <full head SHA>` in your section; the steward merges. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first, then your unmarked issues in the owners table: the release waits for them too. Read "The goal since 24 December" at the top of `PROMPTS.md` for how to group them. During a steward RC freeze, hold merges of unmarked items.
- What blocks 2.2.8 (maintainer): every miscompile up to #3384. From #3385 on, a miscompile only if it affects ordinary code or v2.2.7 does not have it. Anything else only if it is a regression since v2.2.7 that affects real code. Ask the steward to mark a new one.
- Fix the problems you find. A defect outside your PR gets its own issue after a duplicate search, an owner and its own PR. When a review runs to tens of rounds, pick the point of diminishing returns, open issues for the rest and merge. That never covers a miscompile or a false warning that your change adds, unless the maintainer has allowed that case.
- Merge in the batches of "Resume order". `rust` does not require an up-to-date branch. After a re-sync, the shorter gates are enough: `rust-check`, the suites of the crates that overlap, your own programs, green CI and a clean review of the exact head.
- Write `Refs #n`, not `Fixes #n`, in a PR. The issue closes after your replay from a clean build. The steward then repeats the check with programs of its own, so say on the board which merge to check.
- Never answer a BIG-IP question from memory or from `tclsh`. Look in `evidence/bigip/questions/` on `bigip-21-question-answers` and in `notes/release-2.2.8/bigip-questions/` on the audit branch. Send a new question to @00 with the rule, the traffic, the expected log and what another result would change.
- Put a question for the maintainer in your section with the options, your recommendation and what it blocks.
- Before you stop, push everything, set `State`, and write a handoff in your section.

**State on 24 December: the release work of this chunk is done and accepted, and the maintainer has started it again for its open issues.** Read "The goal since 24 December" at the top of `PROMPTS.md`: it says how to work on them. Scope items marked (2.2.8) below are finished: do not redo them, but keep their regressions passing. Open: C223 and C225 of #2911 stay deferred; start from `codex/audit-2911-nested-interp` `142152217`. Check each one on current `rust` first, and read section 05's handoff and the Unassigned pool on the board.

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
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding. Also read "Resume order" at the top of `PROMPTS.md`, and the maintainer's questions and answers at the end of Decisions.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 06` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. A section whose `State` is `stopped` is free to take, however recent its check-in. If it is `active` with a check-in from the last 6 hours by another session, stop and tell your operator.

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
- Do not merge your own PR. When CI is green and the review of the exact head is clean, write `READY TO MERGE <PR> <full head SHA>` in your section; the steward merges. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first, then your unmarked issues in the owners table: the release waits for them too. Read "The goal since 24 December" at the top of `PROMPTS.md` for how to group them. During a steward RC freeze, hold merges of unmarked items.
- What blocks 2.2.8 (maintainer): every miscompile up to #3384. From #3385 on, a miscompile only if it affects ordinary code or v2.2.7 does not have it. Anything else only if it is a regression since v2.2.7 that affects real code. Ask the steward to mark a new one.
- Fix the problems you find. A defect outside your PR gets its own issue after a duplicate search, an owner and its own PR. When a review runs to tens of rounds, pick the point of diminishing returns, open issues for the rest and merge. That never covers a miscompile or a false warning that your change adds, unless the maintainer has allowed that case.
- Merge in the batches of "Resume order". `rust` does not require an up-to-date branch. After a re-sync, the shorter gates are enough: `rust-check`, the suites of the crates that overlap, your own programs, green CI and a clean review of the exact head.
- Write `Refs #n`, not `Fixes #n`, in a PR. The issue closes after your replay from a clean build. The steward then repeats the check with programs of its own, so say on the board which merge to check.
- Never answer a BIG-IP question from memory or from `tclsh`. Look in `evidence/bigip/questions/` on `bigip-21-question-answers` and in `notes/release-2.2.8/bigip-questions/` on the audit branch. Send a new question to @00 with the rule, the traffic, the expected log and what another result would change.
- Put a question for the maintainer in your section with the options, your recommendation and what it blocks.
- Before you stop, push everything, set `State`, and write a handoff in your section.

**State on 24 December: the release work of this chunk is done and accepted, and the maintainer has started it again for its open issues.** Read "The goal since 24 December" at the top of `PROMPTS.md`: it says how to work on them. Scope items marked (2.2.8) below are finished: do not redo them, but keep their regressions passing. Open: the rest of #2994, with #2956, #2993, #3007 and #3224. Check each one on current `rust` first, and read section 06's handoff and the Unassigned pool on the board.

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
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding. Also read "Resume order" at the top of `PROMPTS.md`, and the maintainer's questions and answers at the end of Decisions.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 07` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. A section whose `State` is `stopped` is free to take, however recent its check-in. If it is `active` with a check-in from the last 6 hours by another session, stop and tell your operator.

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
- Do not merge your own PR. When CI is green and the review of the exact head is clean, write `READY TO MERGE <PR> <full head SHA>` in your section; the steward merges. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first, then your unmarked issues in the owners table: the release waits for them too. Read "The goal since 24 December" at the top of `PROMPTS.md` for how to group them. During a steward RC freeze, hold merges of unmarked items.
- What blocks 2.2.8 (maintainer): every miscompile up to #3384. From #3385 on, a miscompile only if it affects ordinary code or v2.2.7 does not have it. Anything else only if it is a regression since v2.2.7 that affects real code. Ask the steward to mark a new one.
- Fix the problems you find. A defect outside your PR gets its own issue after a duplicate search, an owner and its own PR. When a review runs to tens of rounds, pick the point of diminishing returns, open issues for the rest and merge. That never covers a miscompile or a false warning that your change adds, unless the maintainer has allowed that case.
- Merge in the batches of "Resume order". `rust` does not require an up-to-date branch. After a re-sync, the shorter gates are enough: `rust-check`, the suites of the crates that overlap, your own programs, green CI and a clean review of the exact head.
- Write `Refs #n`, not `Fixes #n`, in a PR. The issue closes after your replay from a clean build. The steward then repeats the check with programs of its own, so say on the board which merge to check.
- Never answer a BIG-IP question from memory or from `tclsh`. Look in `evidence/bigip/questions/` on `bigip-21-question-answers` and in `notes/release-2.2.8/bigip-questions/` on the audit branch. Send a new question to @00 with the rule, the traffic, the expected log and what another result would change.
- Put a question for the maintainer in your section with the options, your recommendation and what it blocks.
- Before you stop, push everything, set `State`, and write a handoff in your section.

**State on 24 December: the release work of this chunk is done and accepted, and the maintainer has started it again for its open issues.** Read "The goal since 24 December" at the top of `PROMPTS.md`: it says how to work on them. Scope items marked (2.2.8) below are finished: do not redo them, but keep their regressions passing. Open: none that is recorded as open release work; see the handoff. Check each one on current `rust` first, and read section 07's handoff and the Unassigned pool on the board.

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
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding. Also read "Resume order" at the top of `PROMPTS.md`, and the maintainer's questions and answers at the end of Decisions.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 08` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. A section whose `State` is `stopped` is free to take, however recent its check-in. If it is `active` with a check-in from the last 6 hours by another session, stop and tell your operator.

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
- Do not merge your own PR. When CI is green and the review of the exact head is clean, write `READY TO MERGE <PR> <full head SHA>` in your section; the steward merges. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first, then your unmarked issues in the owners table: the release waits for them too. Read "The goal since 24 December" at the top of `PROMPTS.md` for how to group them. During a steward RC freeze, hold merges of unmarked items.
- What blocks 2.2.8 (maintainer): every miscompile up to #3384. From #3385 on, a miscompile only if it affects ordinary code or v2.2.7 does not have it. Anything else only if it is a regression since v2.2.7 that affects real code. Ask the steward to mark a new one.
- Fix the problems you find. A defect outside your PR gets its own issue after a duplicate search, an owner and its own PR. When a review runs to tens of rounds, pick the point of diminishing returns, open issues for the rest and merge. That never covers a miscompile or a false warning that your change adds, unless the maintainer has allowed that case.
- Merge in the batches of "Resume order". `rust` does not require an up-to-date branch. After a re-sync, the shorter gates are enough: `rust-check`, the suites of the crates that overlap, your own programs, green CI and a clean review of the exact head.
- Write `Refs #n`, not `Fixes #n`, in a PR. The issue closes after your replay from a clean build. The steward then repeats the check with programs of its own, so say on the board which merge to check.
- Never answer a BIG-IP question from memory or from `tclsh`. Look in `evidence/bigip/questions/` on `bigip-21-question-answers` and in `notes/release-2.2.8/bigip-questions/` on the audit branch. Send a new question to @00 with the rule, the traffic, the expected log and what another result would change.
- Put a question for the maintainer in your section with the options, your recommendation and what it blocks.
- Before you stop, push everything, set `State`, and write a handoff in your section.

This is a resume after the stop of 24 December. Read the handoff in section 08 of the board first: it has the exact heads, what passed on which head, and the next command. Older text in that section is history.

Issues that are closed need nothing more, but keep their regressions passing.

Scope, in this order. Items 1 to 3 block 2.2.8 and are a stack. Continue from the `-next` branches: they are the PR heads with later commits and `rust` `b1337f041`. The full stack passed `rust-check`, the registry and compiler suites and 7,940 program runs; the `tcl-cli` suite has to run again.
1. #3293 and #3294: PR #3418, draft, batch 4. Next head `claude/2.2.8-08-3293-next` `c94fefe7b`. Resolve thread 5040853340 when the fix is pushed.
2. #3262, #3282 and #3385: PR #3430, draft, batch 5. Next head `claude/2.2.8-08-3385-next` `501e7da41`.
3. #3340: PR #3438, draft, batch 6. Next head `claude/2.2.8-08-3340-next` `03ecd4803`. It shares four files with 11's #3434.
4. Unmarked, but include them if they are ready before the freeze: PR #3234 (#3019) and PR #3245 (#3017, #3248). Both were green on an old base and need a sync, local gates, their replays and a new PR body. Then post `quiet: completion` for 17.
5. Unmarked: #3450 (test it on #3419 first, which may cover it), #3421, #3441, #3456 (execution traces), #3458, #3459, #3460, #3264, #3263, #3278.

Notes
- Use the `lsp-client` and `tcl-probe` skills, with raw JSON-RPC, settled diagnostics and 0-based LSP positions.
- LSP handlers stay registered and check their enable flags. Diagnostics stay push-only (`AGENTS.md`).

Boundaries
- You own the completion, rename and settle paths in `tcl-lsp-core` and `tcl-lsp-server`.
- TclOO resolution belongs to chunk 06, ensembles to chunk 07 and command identity to chunk 01.
- Chunk 17 later does the completion performance work (#2982, #2986). Post `quiet: completion` when you are done there.

Done when items 1 to 3 are merged, replayed from a clean build of merged `rust`, recorded and closed, and the rest is done or handed off.
````

## 09 Registry, Tk, packs and SpecTcl

````text
You are the agent for chunk 09 (Registry, Tk, packs and SpecTcl) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding. Also read "Resume order" at the top of `PROMPTS.md`, and the maintainer's questions and answers at the end of Decisions.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 09` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. A section whose `State` is `stopped` is free to take, however recent its check-in. If it is `active` with a check-in from the last 6 hours by another session, stop and tell your operator.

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
- Do not merge your own PR. When CI is green and the review of the exact head is clean, write `READY TO MERGE <PR> <full head SHA>` in your section; the steward merges. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first, then your unmarked issues in the owners table: the release waits for them too. Read "The goal since 24 December" at the top of `PROMPTS.md` for how to group them. During a steward RC freeze, hold merges of unmarked items.
- What blocks 2.2.8 (maintainer): every miscompile up to #3384. From #3385 on, a miscompile only if it affects ordinary code or v2.2.7 does not have it. Anything else only if it is a regression since v2.2.7 that affects real code. Ask the steward to mark a new one.
- Fix the problems you find. A defect outside your PR gets its own issue after a duplicate search, an owner and its own PR. When a review runs to tens of rounds, pick the point of diminishing returns, open issues for the rest and merge. That never covers a miscompile or a false warning that your change adds, unless the maintainer has allowed that case.
- Merge in the batches of "Resume order". `rust` does not require an up-to-date branch. After a re-sync, the shorter gates are enough: `rust-check`, the suites of the crates that overlap, your own programs, green CI and a clean review of the exact head.
- Write `Refs #n`, not `Fixes #n`, in a PR. The issue closes after your replay from a clean build. The steward then repeats the check with programs of its own, so say on the board which merge to check.
- Never answer a BIG-IP question from memory or from `tclsh`. Look in `evidence/bigip/questions/` on `bigip-21-question-answers` and in `notes/release-2.2.8/bigip-questions/` on the audit branch. Send a new question to @00 with the rule, the traffic, the expected log and what another result would change.
- Put a question for the maintainer in your section with the options, your recommendation and what it blocks.
- Before you stop, push everything, set `State`, and write a handoff in your section.

**State on 24 December: the release work of this chunk is done and accepted, and the maintainer has started it again for its open issues.** Read "The goal since 24 December" at the top of `PROMPTS.md`: it says how to work on them. Scope items marked (2.2.8) below are finished: do not redo them, but keep their regressions passing. Open: #2955, #2957, #3137, #2299 and the pack issues in the pool. Check each one on current `rust` first, and read section 09's handoff and the Unassigned pool on the board.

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
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding. Also read "Resume order" at the top of `PROMPTS.md`, and the maintainer's questions and answers at the end of Decisions.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 10` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. A section whose `State` is `stopped` is free to take, however recent its check-in. If it is `active` with a check-in from the last 6 hours by another session, stop and tell your operator.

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
- Do not merge your own PR. When CI is green and the review of the exact head is clean, write `READY TO MERGE <PR> <full head SHA>` in your section; the steward merges. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first, then your unmarked issues in the owners table: the release waits for them too. Read "The goal since 24 December" at the top of `PROMPTS.md` for how to group them. During a steward RC freeze, hold merges of unmarked items.
- What blocks 2.2.8 (maintainer): every miscompile up to #3384. From #3385 on, a miscompile only if it affects ordinary code or v2.2.7 does not have it. Anything else only if it is a regression since v2.2.7 that affects real code. Ask the steward to mark a new one.
- Fix the problems you find. A defect outside your PR gets its own issue after a duplicate search, an owner and its own PR. When a review runs to tens of rounds, pick the point of diminishing returns, open issues for the rest and merge. That never covers a miscompile or a false warning that your change adds, unless the maintainer has allowed that case.
- Merge in the batches of "Resume order". `rust` does not require an up-to-date branch. After a re-sync, the shorter gates are enough: `rust-check`, the suites of the crates that overlap, your own programs, green CI and a clean review of the exact head.
- Write `Refs #n`, not `Fixes #n`, in a PR. The issue closes after your replay from a clean build. The steward then repeats the check with programs of its own, so say on the board which merge to check.
- Never answer a BIG-IP question from memory or from `tclsh`. Look in `evidence/bigip/questions/` on `bigip-21-question-answers` and in `notes/release-2.2.8/bigip-questions/` on the audit branch. Send a new question to @00 with the rule, the traffic, the expected log and what another result would change.
- Put a question for the maintainer in your section with the options, your recommendation and what it blocks.
- Before you stop, push everything, set `State`, and write a handoff in your section.

**State on 24 December: the release work of this chunk is done and accepted, and the maintainer has started it again for its open issues.** Read "The goal since 24 December" at the top of `PROMPTS.md`: it says how to work on them. Scope items marked (2.2.8) below are finished: do not redo them, but keep their regressions passing. Open: #3074, #3002, #3005 and #2189; see the handoff for branches. Check each one on current `rust` first, and read section 10's handoff and the Unassigned pool on the board.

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
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding. Also read "Resume order" at the top of `PROMPTS.md`, and the maintainer's questions and answers at the end of Decisions.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 11` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. A section whose `State` is `stopped` is free to take, however recent its check-in. If it is `active` with a check-in from the last 6 hours by another session, stop and tell your operator.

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
- Do not merge your own PR. When CI is green and the review of the exact head is clean, write `READY TO MERGE <PR> <full head SHA>` in your section; the steward merges. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first, then your unmarked issues in the owners table: the release waits for them too. Read "The goal since 24 December" at the top of `PROMPTS.md` for how to group them. During a steward RC freeze, hold merges of unmarked items.
- What blocks 2.2.8 (maintainer): every miscompile up to #3384. From #3385 on, a miscompile only if it affects ordinary code or v2.2.7 does not have it. Anything else only if it is a regression since v2.2.7 that affects real code. Ask the steward to mark a new one.
- Fix the problems you find. A defect outside your PR gets its own issue after a duplicate search, an owner and its own PR. When a review runs to tens of rounds, pick the point of diminishing returns, open issues for the rest and merge. That never covers a miscompile or a false warning that your change adds, unless the maintainer has allowed that case.
- Merge in the batches of "Resume order". `rust` does not require an up-to-date branch. After a re-sync, the shorter gates are enough: `rust-check`, the suites of the crates that overlap, your own programs, green CI and a clean review of the exact head.
- Write `Refs #n`, not `Fixes #n`, in a PR. The issue closes after your replay from a clean build. The steward then repeats the check with programs of its own, so say on the board which merge to check.
- Never answer a BIG-IP question from memory or from `tclsh`. Look in `evidence/bigip/questions/` on `bigip-21-question-answers` and in `notes/release-2.2.8/bigip-questions/` on the audit branch. Send a new question to @00 with the rule, the traffic, the expected log and what another result would change.
- Put a question for the maintainer in your section with the options, your recommendation and what it blocks.
- Before you stop, push everything, set `State`, and write a handoff in your section.

Work in both runtimes, TclVM (`rust/tcl-vm`) and the standalone runtime (`runtime/rust`). Compare against all pinned C Tcl releases, and keep `cargo xtask command-backing --check` honest.

This is a resume after the stop of 24 December. Read the handoff in section 11 of the board first: it has the exact heads, what passed on which head, and the next command. Older text in that section is history.

Issues that are closed need nothing more, but keep their regressions passing.

Scope, in this order. Items 1 to 3 block 2.2.8.
1. #3355: PR #3424, head `8ad16e595`, batch 3. Reviewed, gates pass, CI was running. Merge when green.
2. #3296 with #3338 and #3345: PR #3434, draft, head `afa0bf533`, batch 6, built on #3424. Every gate passes on that head. Re-sync after #3424 and agree the four shared files with @08 (#3438).
3. #3347 with #3297 and #3436: `claude/2.2.8-11-3347` `58a6db5a3`, no PR, built on 01's #3419. The full gates have not run on this head. Open the PR when #3419 is in.
4. Unmarked, nearly ready: #3247 (`claude/2.2.8-11-3247` `20b3e600d`) and #3258 (`claude/2.2.8-11-3258` `61b416387`). Both need suites, gates and a PR.
5. Unmarked: #3437, #3406, #3407, #3408, #3257, #3363, #3364, #3366.

Post-RC: #3013, #3008, #3076, #3077 and the runtime rows of #2545.

Boundaries
- You own the variable, array, info and frame modules of both runtimes.
- Use the S4 variable-miss classification owner and never re-derive it.
- Chunks 10 and 12 share these crates, so list exact modules under `Touching`.

Done when items 1 to 3 are merged, replayed from a clean build of merged `rust`, recorded and closed, and the rest is done or handed off.
````

## 12 Runtimes: values, strings, numbers, encoding and regex

````text
You are the agent for chunk 12 (Runtimes: values, strings, numbers, encoding and regex) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding. Also read "Resume order" at the top of `PROMPTS.md`, and the maintainer's questions and answers at the end of Decisions.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 12` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. A section whose `State` is `stopped` is free to take, however recent its check-in. If it is `active` with a check-in from the last 6 hours by another session, stop and tell your operator.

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
- Do not merge your own PR. When CI is green and the review of the exact head is clean, write `READY TO MERGE <PR> <full head SHA>` in your section; the steward merges. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first, then your unmarked issues in the owners table: the release waits for them too. Read "The goal since 24 December" at the top of `PROMPTS.md` for how to group them. During a steward RC freeze, hold merges of unmarked items.
- What blocks 2.2.8 (maintainer): every miscompile up to #3384. From #3385 on, a miscompile only if it affects ordinary code or v2.2.7 does not have it. Anything else only if it is a regression since v2.2.7 that affects real code. Ask the steward to mark a new one.
- Fix the problems you find. A defect outside your PR gets its own issue after a duplicate search, an owner and its own PR. When a review runs to tens of rounds, pick the point of diminishing returns, open issues for the rest and merge. That never covers a miscompile or a false warning that your change adds, unless the maintainer has allowed that case.
- Merge in the batches of "Resume order". `rust` does not require an up-to-date branch. After a re-sync, the shorter gates are enough: `rust-check`, the suites of the crates that overlap, your own programs, green CI and a clean review of the exact head.
- Write `Refs #n`, not `Fixes #n`, in a PR. The issue closes after your replay from a clean build. The steward then repeats the check with programs of its own, so say on the board which merge to check.
- Never answer a BIG-IP question from memory or from `tclsh`. Look in `evidence/bigip/questions/` on `bigip-21-question-answers` and in `notes/release-2.2.8/bigip-questions/` on the audit branch. Send a new question to @00 with the rule, the traffic, the expected log and what another result would change.
- Put a question for the maintainer in your section with the options, your recommendation and what it blocks.
- Before you stop, push everything, set `State`, and write a handoff in your section.

**State on 24 December: the release work of this chunk is done and accepted, and the maintainer has started it again for its open issues.** Read "The goal since 24 December" at the top of `PROMPTS.md`: it says how to work on them. Scope items marked (2.2.8) below are finished: do not redo them, but keep their regressions passing. Open: #2933 C167 (`codex/2.2.8-12-2933` `bf533f9b4`), #3000, #2999, #3004, #3011, #2997, #2129, #3016 and #2998. Check each one on current `rust` first, and read section 12's handoff and the Unassigned pool on the board.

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
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding. Also read "Resume order" at the top of `PROMPTS.md`, and the maintainer's questions and answers at the end of Decisions.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 13` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. A section whose `State` is `stopped` is free to take, however recent its check-in. If it is `active` with a check-in from the last 6 hours by another session, stop and tell your operator.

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
- Do not merge your own PR. When CI is green and the review of the exact head is clean, write `READY TO MERGE <PR> <full head SHA>` in your section; the steward merges. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first, then your unmarked issues in the owners table: the release waits for them too. Read "The goal since 24 December" at the top of `PROMPTS.md` for how to group them. During a steward RC freeze, hold merges of unmarked items.
- What blocks 2.2.8 (maintainer): every miscompile up to #3384. From #3385 on, a miscompile only if it affects ordinary code or v2.2.7 does not have it. Anything else only if it is a regression since v2.2.7 that affects real code. Ask the steward to mark a new one.
- Fix the problems you find. A defect outside your PR gets its own issue after a duplicate search, an owner and its own PR. When a review runs to tens of rounds, pick the point of diminishing returns, open issues for the rest and merge. That never covers a miscompile or a false warning that your change adds, unless the maintainer has allowed that case.
- Merge in the batches of "Resume order". `rust` does not require an up-to-date branch. After a re-sync, the shorter gates are enough: `rust-check`, the suites of the crates that overlap, your own programs, green CI and a clean review of the exact head.
- Write `Refs #n`, not `Fixes #n`, in a PR. The issue closes after your replay from a clean build. The steward then repeats the check with programs of its own, so say on the board which merge to check.
- Never answer a BIG-IP question from memory or from `tclsh`. Look in `evidence/bigip/questions/` on `bigip-21-question-answers` and in `notes/release-2.2.8/bigip-questions/` on the audit branch. Send a new question to @00 with the rule, the traffic, the expected log and what another result would change.
- Put a question for the maintainer in your section with the options, your recommendation and what it blocks.
- Before you stop, push everything, set `State`, and write a handoff in your section.

Use the `bytecode-compare` skill against the pinned tclsh disassembly for 8.4–9.1.

This is a resume after the stop of 24 December. Read the handoff in section 13 of the board first: it has the exact heads, what passed on which head, and the next command. Older text in that section is history.

Issues that are closed need nothing more, but keep their regressions passing.

Scope, in this order. Items 1 to 4 block 2.2.8.
1. #3332, #3353, #3376, #3377, #3378, #3379 and #3387: PR #3448, draft, head `5d405aaf5`, batch 3. Thread 5044745246 (P1) looks right: make `has_unescaped_subst` use `tcl_lexer::var_ref_extent`, and check that every caller has the lexer configuration that it needs. Then the etherparse commit, `rust`, all gates, one push.
2. #3425, #3439, #3446 and #3451: `claude/2.2.8-13-3425` `0c5fc44fa`, no PR, batch 4.
   - One unit test still expects the old result (`hidden_reads_are_what_the_ssa_does_not_record`).
   - `[array exists a]` after `lmap a($i)` is still folded to 0. That is part of #3451.
   - Gates have not run to the end.
3. #3371 with #3283, #3346 and #3411: `claude/2.2.8-13-3371` `6c3a2f605`, no PR, built on 01's #3419. One real failure is left: a `tailcall` in a namespace lambda. Expect conflicts in `cfg_lower.rs`, `cfg_builder/mod.rs` and `inline_uplevel.rs`.
4. #2544: the Tcl 9.1 `try` bytecode must jump through one table, as tclsh 9.1 does. The maintainer decided on 24 December to do it before 2.2.8. Do it after items 1 to 3, in its own PR. Compare `TclCompileTryCmd` in 9.0 and 9.1 first, agree the VM part with @11, and run the whole `try` matrix on 8.6 to 9.1, because it changes the compiler and the VM late in the release.
5. Unmarked: #3443, #3395, #3396, #3415, #3416, #3461, #3321, #3322, #3323.
6. After 2.2.8 (maintainer, 24 December): C160 of #3014, the wording of the `binary encode` error under 8.4 and 8.5.

Boundaries
- You own `tcl-bytecode`, codegen and `tcl dis`.
- The VM runtime rows of #2545 (C181, C184, C185) belong to chunk 11.

Done when items 1 to 4 are merged, replayed from a clean build of merged `rust`, recorded and closed, and the rest is done or handed off.
````

## 14 Parser consumers and small diagnostics

````text
You are the agent for chunk 14 (Parser consumers and small diagnostics) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding. Also read "Resume order" at the top of `PROMPTS.md`, and the maintainer's questions and answers at the end of Decisions.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 14` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. A section whose `State` is `stopped` is free to take, however recent its check-in. If it is `active` with a check-in from the last 6 hours by another session, stop and tell your operator.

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
- Do not merge your own PR. When CI is green and the review of the exact head is clean, write `READY TO MERGE <PR> <full head SHA>` in your section; the steward merges. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first, then your unmarked issues in the owners table: the release waits for them too. Read "The goal since 24 December" at the top of `PROMPTS.md` for how to group them. During a steward RC freeze, hold merges of unmarked items.
- What blocks 2.2.8 (maintainer): every miscompile up to #3384. From #3385 on, a miscompile only if it affects ordinary code or v2.2.7 does not have it. Anything else only if it is a regression since v2.2.7 that affects real code. Ask the steward to mark a new one.
- Fix the problems you find. A defect outside your PR gets its own issue after a duplicate search, an owner and its own PR. When a review runs to tens of rounds, pick the point of diminishing returns, open issues for the rest and merge. That never covers a miscompile or a false warning that your change adds, unless the maintainer has allowed that case.
- Merge in the batches of "Resume order". `rust` does not require an up-to-date branch. After a re-sync, the shorter gates are enough: `rust-check`, the suites of the crates that overlap, your own programs, green CI and a clean review of the exact head.
- Write `Refs #n`, not `Fixes #n`, in a PR. The issue closes after your replay from a clean build. The steward then repeats the check with programs of its own, so say on the board which merge to check.
- Never answer a BIG-IP question from memory or from `tclsh`. Look in `evidence/bigip/questions/` on `bigip-21-question-answers` and in `notes/release-2.2.8/bigip-questions/` on the audit branch. Send a new question to @00 with the rule, the traffic, the expected log and what another result would change.
- Put a question for the maintainer in your section with the options, your recommendation and what it blocks.
- Before you stop, push everything, set `State`, and write a handoff in your section.

This is a resume after the stop of 24 December. Read the handoff in section 14 of the board first: it has the exact heads, what passed on which head, and the next command. Older text in that section is history.

Issues that are closed need nothing more, but keep their regressions passing.

Scope, in this order. Items 1 to 4 block 2.2.8.
1. #3369, #3393, #3394 and #3457: PR #3432, draft, batch 3. Next head `claude/2.2.8-14-3369-wip` `10c475824`. Run the `tcl-cli` suite, push, ask for a review of the new head. The steward ran the two programs of #3457 on that head: both are right. Add them to the PR's tests, and add `Refs #3457`.
2. #3409 and #3420, with #3426 (unmarked): PR #3442, draft, batch 4. Next head `claude/2.2.8-14-3409-wip` `7228b875f`. The answer for thread 5043960321 is in your handoff. `tcl-cli`, `prep-pr` and `ctx.py` have to run. Re-sync after #3391, #3424 and #3430.
3. #3089: O109 deletes a store before a write in a short-circuited operand. Not started. After #3419.
4. #3452 (maintainer, 24 December): O124 comments out a proc that an iRule runs with `call $name`. Keep every proc when a `call` has an unknown name, and keep the named one when the name is known. Not started. Do it straight after item 1.
5. Unmarked, complete: PR #3445 (#3327), head `16d6e51d9`, batch 4.
6. Unmarked: #3359 (a `"` inside `${…}` ends the quoted word), #3455 (two files from `tcl minify --aggressive` share alias variables; see M3 on the board), #3454.
7. After 2.2.8 (maintainer, 24 December): C179 of #3010, a Tcl-wide warning for a `!`, `-`, `~` or `+` operand that is known not to be a number.

Boundaries
- You own the shared name scanner consumers, the `tcl-irules` and BIG-IP diagnostics, the W230 interval checker and the T100 pipeline.
- #2711–#2729 belong to another chat, so do not touch iRules lint features.

Done when items 1 to 4 are merged, replayed from a clean build of merged `rust`, recorded and closed, and the rest is done or handed off.
````

## 15 Test infrastructure and tooling

````text
You are the agent for chunk 15 (Test infrastructure and tooling) of the tcl-lsp 2.2.8 backlog in bitwisecook/tcl-lsp. Other agents, possibly on other harnesses and models, work the other chunks at the same time. They share none of your tools or memory, so coordinate with them only through the whiteboard, GitHub issues and PRs, and the audit tracker.

Start-up
1. Run `git fetch origin rust coord/whiteboard codex/audit-checkpoint-166b8926`. If `origin/coord/whiteboard` still does not exist, your clone tracks a single branch. Fetch each branch as `git fetch origin '+refs/heads/<branch>:refs/remotes/origin/<branch>'` instead.
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding. Also read "Resume order" at the top of `PROMPTS.md`, and the maintainer's questions and answers at the end of Decisions.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 15` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. A section whose `State` is `stopped` is free to take, however recent its check-in. If it is `active` with a check-in from the last 6 hours by another session, stop and tell your operator.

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
- Do not merge your own PR. When CI is green and the review of the exact head is clean, write `READY TO MERGE <PR> <full head SHA>` in your section; the steward merges. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first, then your unmarked issues in the owners table: the release waits for them too. Read "The goal since 24 December" at the top of `PROMPTS.md` for how to group them. During a steward RC freeze, hold merges of unmarked items.
- What blocks 2.2.8 (maintainer): every miscompile up to #3384. From #3385 on, a miscompile only if it affects ordinary code or v2.2.7 does not have it. Anything else only if it is a regression since v2.2.7 that affects real code. Ask the steward to mark a new one.
- Fix the problems you find. A defect outside your PR gets its own issue after a duplicate search, an owner and its own PR. When a review runs to tens of rounds, pick the point of diminishing returns, open issues for the rest and merge. That never covers a miscompile or a false warning that your change adds, unless the maintainer has allowed that case.
- Merge in the batches of "Resume order". `rust` does not require an up-to-date branch. After a re-sync, the shorter gates are enough: `rust-check`, the suites of the crates that overlap, your own programs, green CI and a clean review of the exact head.
- Write `Refs #n`, not `Fixes #n`, in a PR. The issue closes after your replay from a clean build. The steward then repeats the check with programs of its own, so say on the board which merge to check.
- Never answer a BIG-IP question from memory or from `tclsh`. Look in `evidence/bigip/questions/` on `bigip-21-question-answers` and in `notes/release-2.2.8/bigip-questions/` on the audit branch. Send a new question to @00 with the rule, the traffic, the expected log and what another result would change.
- Put a question for the maintainer in your section with the options, your recommendation and what it blocks.
- Before you stop, push everything, set `State`, and write a handoff in your section.

**State on 24 December: the release work of this chunk is done and accepted, and the maintainer has started it again for its open issues.** Read "The goal since 24 December" at the top of `PROMPTS.md`: it says how to work on them. Scope items marked (2.2.8) below are finished: do not redo them, but keep their regressions passing. Open: #3015 (`codex/2.2.8-15-3015` `d19d94841`), #2977 (`codex/2.2.8-15-2977` `b4323ac17`), the Tcllib hook, #2295, #2976 and #2991. Check each one on current `rust` first, and read section 15's handoff and the Unassigned pool on the board.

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
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding. Also read "Resume order" at the top of `PROMPTS.md`, and the maintainer's questions and answers at the end of Decisions.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 16` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. A section whose `State` is `stopped` is free to take, however recent its check-in. If it is `active` with a check-in from the last 6 hours by another session, stop and tell your operator.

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
- Do not merge your own PR. When CI is green and the review of the exact head is clean, write `READY TO MERGE <PR> <full head SHA>` in your section; the steward merges. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first, then your unmarked issues in the owners table: the release waits for them too. Read "The goal since 24 December" at the top of `PROMPTS.md` for how to group them. During a steward RC freeze, hold merges of unmarked items.
- What blocks 2.2.8 (maintainer): every miscompile up to #3384. From #3385 on, a miscompile only if it affects ordinary code or v2.2.7 does not have it. Anything else only if it is a regression since v2.2.7 that affects real code. Ask the steward to mark a new one.
- Fix the problems you find. A defect outside your PR gets its own issue after a duplicate search, an owner and its own PR. When a review runs to tens of rounds, pick the point of diminishing returns, open issues for the rest and merge. That never covers a miscompile or a false warning that your change adds, unless the maintainer has allowed that case.
- Merge in the batches of "Resume order". `rust` does not require an up-to-date branch. After a re-sync, the shorter gates are enough: `rust-check`, the suites of the crates that overlap, your own programs, green CI and a clean review of the exact head.
- Write `Refs #n`, not `Fixes #n`, in a PR. The issue closes after your replay from a clean build. The steward then repeats the check with programs of its own, so say on the board which merge to check.
- Never answer a BIG-IP question from memory or from `tclsh`. Look in `evidence/bigip/questions/` on `bigip-21-question-answers` and in `notes/release-2.2.8/bigip-questions/` on the audit branch. Send a new question to @00 with the rule, the traffic, the expected log and what another result would change.
- Put a question for the maintainer in your section with the options, your recommendation and what it blocks.
- Before you stop, push everything, set `State`, and write a handoff in your section.

**The maintainer has started this chunk before the release (24 December).** Read "The goal since 24 December" at the top of `PROMPTS.md`. Chunks 10 to 13 still change these runtimes: measure first, and agree every file with them before you edit. Nothing here has been started.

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
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding. Also read "Resume order" at the top of `PROMPTS.md`, and the maintainer's questions and answers at the end of Decisions.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 17` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. A section whose `State` is `stopped` is free to take, however recent its check-in. If it is `active` with a check-in from the last 6 hours by another session, stop and tell your operator.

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
- Do not merge your own PR. When CI is green and the review of the exact head is clean, write `READY TO MERGE <PR> <full head SHA>` in your section; the steward merges. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first, then your unmarked issues in the owners table: the release waits for them too. Read "The goal since 24 December" at the top of `PROMPTS.md` for how to group them. During a steward RC freeze, hold merges of unmarked items.
- What blocks 2.2.8 (maintainer): every miscompile up to #3384. From #3385 on, a miscompile only if it affects ordinary code or v2.2.7 does not have it. Anything else only if it is a regression since v2.2.7 that affects real code. Ask the steward to mark a new one.
- Fix the problems you find. A defect outside your PR gets its own issue after a duplicate search, an owner and its own PR. When a review runs to tens of rounds, pick the point of diminishing returns, open issues for the rest and merge. That never covers a miscompile or a false warning that your change adds, unless the maintainer has allowed that case.
- Merge in the batches of "Resume order". `rust` does not require an up-to-date branch. After a re-sync, the shorter gates are enough: `rust-check`, the suites of the crates that overlap, your own programs, green CI and a clean review of the exact head.
- Write `Refs #n`, not `Fixes #n`, in a PR. The issue closes after your replay from a clean build. The steward then repeats the check with programs of its own, so say on the board which merge to check.
- Never answer a BIG-IP question from memory or from `tclsh`. Look in `evidence/bigip/questions/` on `bigip-21-question-answers` and in `notes/release-2.2.8/bigip-questions/` on the audit branch. Send a new question to @00 with the rule, the traffic, the expected log and what another result would change.
- Put a question for the maintainer in your section with the options, your recommendation and what it blocks.
- Before you stop, push everything, set `State`, and write a handoff in your section.

**State on 24 December: the release work of this chunk is done and accepted, and the maintainer has started it again for its open issues.** Read "The goal since 24 December" at the top of `PROMPTS.md`: it says how to work on them. Scope items marked (2.2.8) below are finished: do not redo them, but keep their regressions passing. Open: phase 2 (fixes) and #3179, #3180, #3181. Phase 2 is open; read the numbers of phase 1 first, and agree every analyser file with the chunk that is working in it. Check each one on current `rust` first, and read section 17's handoff and the Unassigned pool on the board.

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
2. Read all of `WHITEBOARD.md` on `origin/coord/whiteboard`. Its Protocol section is binding. Also read "Resume order" at the top of `PROMPTS.md`, and the maintainer's questions and answers at the end of Decisions.
3. Read `AGENTS.md` on `origin/rust`. On the audit branch, read `CONTINUE.md`, `notes/release-2.2.8/PLAN.md` and your issues' `TODO.md` entries. Before each issue, read its `notes/<issue>/` and `patches/<issue>`.
4. Claim `### 18` on the board: owner as harness / model / session id, `State: active`, the `rust` SHA and your branch. Push the board before you write code. A section whose `State` is `stopped` is free to take, however recent its check-in. If it is `active` with a check-in from the last 6 hours by another session, stop and tell your operator.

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
- Do not merge your own PR. When CI is green and the review of the exact head is clean, write `READY TO MERGE <PR> <full head SHA>` in your section; the steward merges. Replay from a clean build of the merge, then record it on the issue, in the tracker (JSON, then `python3 render-todo.py`; never hand-edit `TODO.md`) and on the board.
- Use Sonnet or Opus subagents (or your harness's equivalent) as each task needs:
  - Sonnet for well-scoped mechanical work: code search, pinned-Tcl replays across releases, benchmark runs and drafting receipts.
  - Opus for root-cause analysis, shared-owner design and an independent review of your diff.

  Brief each subagent fully, because it sees only your prompt. Give every subagent that builds its own worktree and `source scripts/dev/agent-build-env.sh`. A shared `CARGO_TARGET_DIR` gives results you cannot trust. Check what a subagent reports before you rely on it. Only you push, open PRs and edit the board, and you record your subagents' work in your section.
- Do (2.2.8) items first, then your unmarked issues in the owners table: the release waits for them too. Read "The goal since 24 December" at the top of `PROMPTS.md` for how to group them. During a steward RC freeze, hold merges of unmarked items.
- What blocks 2.2.8 (maintainer): every miscompile up to #3384. From #3385 on, a miscompile only if it affects ordinary code or v2.2.7 does not have it. Anything else only if it is a regression since v2.2.7 that affects real code. Ask the steward to mark a new one.
- Fix the problems you find. A defect outside your PR gets its own issue after a duplicate search, an owner and its own PR. When a review runs to tens of rounds, pick the point of diminishing returns, open issues for the rest and merge. That never covers a miscompile or a false warning that your change adds, unless the maintainer has allowed that case.
- Merge in the batches of "Resume order". `rust` does not require an up-to-date branch. After a re-sync, the shorter gates are enough: `rust-check`, the suites of the crates that overlap, your own programs, green CI and a clean review of the exact head.
- Write `Refs #n`, not `Fixes #n`, in a PR. The issue closes after your replay from a clean build. The steward then repeats the check with programs of its own, so say on the board which merge to check.
- Never answer a BIG-IP question from memory or from `tclsh`. Look in `evidence/bigip/questions/` on `bigip-21-question-answers` and in `notes/release-2.2.8/bigip-questions/` on the audit branch. Send a new question to @00 with the rule, the traffic, the expected log and what another result would change.
- Put a question for the maintainer in your section with the options, your recommendation and what it blocks.
- Before you stop, push everything, set `State`, and write a handoff in your section.

**Merge hold: #3090 does not merge until the maintainer has released 2.2.8 and the steward posts clearance.** It removes `f5-query` from this repository's builds and about 176,000 lines, so merging it earlier would change the release payload and void the RC checks. Preparing it, pushing it and running CI now is fine.

**State on 24 December:** nobody has claimed this chunk. #3090 is at `ea0ad2777`, conflicts with `rust` and has no check runs. `rust` has moved a long way since, and it will move again until the release, so a sync shortly before the release saves work.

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
