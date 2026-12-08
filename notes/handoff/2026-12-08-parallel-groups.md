# Parallel work groups (2026-12-08)

Split by the code each group touches, so agents can work at the same time. The owner is handing groups 1–4 to
separate agents. This session keeps #2247 and the queue that must follow it. Statuses in status.json change to
`other chat` only when an agent claims its group.

Common rules for every group: start from current `origin/rust`, read AGENTS.md, TODO.md, status.json,
findings.json, worktrees.tsv and the issue's notes/ before applying any archived patch (check base, scope and test
status). Check GitHub and the tracker for an existing owner first. Reproduce on fresh binaries with
`.claude/skills/tcl-probe/tcl_probe.py --require-fresh` (`--show-suppressed` for CLI diagnostics) and the
manifest-pinned interpreters from `make ensure-tcl-deps` (8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0). Watch each
regression fail first; one product commit and one PR per issue. Use a per-worktree target dir
(`source scripts/dev/agent-build-env.sh`). BIG-IP questions go to `evidence/bigip/questions/` on
`bigip-21-question-answers` (README + TEMPLATE), not answered from memory.

## 1. W105 additive-callback exemption — #2288 / C13

- Area: `tcl-registry` (a per-argument declaration that a script argument may start with `+` to append, as Tk
  `bind` allows, with native/SpecTcl parity) and the existing W105 check in analyser diagnostics.
- Receipts: notes/2288/registry-owner.md, TODO C13. `eval +[build]` must draw W105; Tk `bind … +script` stays clean.
- Does not touch `ssa.rs` or the `DictWith` analyser hook.

## 2. TclVM runtime (`tcl-vm` crate)

- Interp family: #2273, #2275, #2276. Error codes: #2342, #2349. Others: #2183, #2310, #2313, #2337, #2484, #2489.
- Disjoint from the compiler's analysis; compare against pinned C Tcl.

## 3. Bytecode disassembly

- #2490, #2542, #2544, #2545. Codegen and `tcl dis` display against pinned 8.5–9.1 listings (bytecode-compare
  skill).

## 4. Editor features (LSP only)

- Semantic tokens #2287, TclOO references #2599, extract refactor #2635, formatter #2667, W123 message parsing
  #2426.

## Kept here, serialised after #2247 (same liveness/SSA code)

- #2246 (`dict unset` before `dict with`), #2262, #2263, #2264, #2410 (dead store, O126 forwarding), #2268 (W211 on
  an array element), W210 family #2290, #2371, #2372, #2374, #2441.

## Cheap, any lane

- #2266 (MCP tools missing from the KCS table), #2254 (dead hover helpers in tcl-lsp-core).
