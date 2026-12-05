# Item 285 — iRules diagnostic rules

**[in progress]** 5 December 2026. Started from `4aaab76deb` on `work`.
The [plan](../../plan.md) and [step 12](../../../../design/compiler/crate-split/12-diagnostics-optimiser.md)
define the source ownership and acceptance checks.

## Implementation

- `tcl-irules` holds the event and resolved-cell rules, the whole-unit flow
  checks and their typed payloads. The analyser supplies the same positioned
  source and binding facts through its rule interfaces.
- `tcl_irules::analyser` registers the set for hosts that accept iRules. The
  rules check the resolved analyser profile. Whole-unit compiler findings
  keep their source evidence and the LSP database passes through the site's
  configured generic variable patterns. Whole-document profile hints keep
  the full-walk evidence boundary while incremental walks start with a
  fresh rule memo. The rule set also supplies interpreter-visible built-in
  names and the policy for dynamic bodies that can introduce commands.
- Compiler findings carry a library-owned payload in the generic envelope.
  The IDE adapter validates the typed iRules payload and projects its existing
  JSON fields.
- The diagnostic emission and retired API gates follow the moved rule owners.

The concurrent item 258 landed at `9ea9ba123` while this change was in progress.
The merge keeps the unit extraction and uses its `tcl-unit` API from the domain
rules. The integration suite is still named `tcl-compiler-it`. The later merge of
`db44473a` supplies the unit-split lint and ownership follow-ups.
The first verification incorporates the per-release Tcl runtime
changes from `b6e835bde`. The next merge brings in the additional Tcl VM
conformance and LSP discovery changes from `18139a32f`.

## Checks

The source-boundary check passed. The three iRules rule modules are in
`tcl-irules`, and `tcl-diagnostics` names no iRules-only module. CLI, LSP, MCP,
and the other hosts register the set, including package and declaration
discovery. `make xtask-gates` passed all 50 gates on the tree with the
per-release runtime merge. `make rust-check-lint` passed at `38d80183b`.
The full LSP failset and pre-push gate are pending. All four numbered LSP
shards matched the starting failure sets by name. Item 258 recorded 1,576
compiler failures and 1,380 LSP failures in its own earlier runs.
[Item 258 handover](../258/README.md)

Four earlier compiler tests needed to call the registered analyser or compiler
pipeline and validate the library-owned payload. The two retained-evidence
checks, the payload check and the loader-refusal check all pass in the merged
build. The host lockfile check also passes.

The full `tcl-compiler-it` comparison at `e2f0bdbc7` found 1,576 failures
and no new failing names. The sole difference was
`phi_undef_memo::switch_empty_arm_stages_analyse_in_linear_time`, which
passed. The baseline recorded a failure at the ten-second timing assertion.
A focused retry of the merged binary passed in 2.93 seconds. The candidate's
sorted failset SHA-256 is
`d956eb2722357c63ddc5f27fcefd8ca7a600464bbc770ab7d15036c3165fe958`.

Both starting suites matched the published item 283 counts. The counts
and SHA-256 values are for the sorted lists of failing test names.

| Suite | Failures | SHA-256 |
|---|---:|---|
| `tcl-compiler-it` | 1,577 | `6f3c7e04b94959b5e0422fd55c5fc2eb475cd8fe15d94b27474193ceca12b1ed` |
| `tcl-lsp-it` | 1,380 | `8ecdfd7f852ceafe7d06c668656f51e339587248b1d33bc68572c8f5c8769ab2` |

The runs used `RUST_MIN_STACK=67108864`, left `TCL_LIBRARY` unset and
selected the pinned C Tcl and Jim executables.

The starting and candidate CLIs both reproduced all 15 iRules outputs in the
repository’s item 283 archive byte for byte. The public analyser produced byte-identical
spans, severities, codes, messages and fixes before and after the move on
those inputs. The paired output SHA-256 is
`68130196825a7c5f26bde701cc4b279da69ae8f2e0f18ad26e5e43b716dbb383`.
The public registration test passed with the rule absent, present and
registered for plain Tcl.
[Archived comparisons](../crate-split-comparisons/README.md)

Five pinned C Tcl builds
(8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0) and Jim 0.84-15-g2f8e155 agree
on the loop advisory's witness. Starting at 1 and decrementing by 2 yields
−1, which satisfies the nonzero condition and fails the positive condition.

The corpus was fetched with `scripts/dev/fetch-irules-corpus.sh`. The
comparison manifest contains 418 native source files, event-bearing text
files, reStructuredText code blocks and in-repo fixtures combined. Text
inputs use `.irul` copies so the CLI accepts them. The baseline uses
`4aaab76deb` and the command `tcl diag --dialect f5-irules --json`.
Both CLIs emitted 6,269 diagnostics across all 418 inputs. The JSON and
standard-error summaries were byte-identical, including after the per-release
runtime merge. Their shared JSON SHA-256 is
`ac7d0899753d57e66244a9d1fc14a1644cfcc63ba33b4ccd491e52544852697d`.

| Repository | Revision |
|---|---|
| [0xHiteshPatel/HTTP_Debug_iRule](https://github.com/0xHiteshPatel/HTTP_Debug_iRule) | `f86aff4adab021fba7b158914b8c1ae0f7f8b142` |
| [JuergenMang/f5-irules-json](https://github.com/JuergenMang/f5-irules-json) | `b36836d6ed19726d76dadfe5114ebed32e6f7f82` |
| [e-XpertSolutions/f5](https://github.com/e-XpertSolutions/f5) | `702f20826ea475201f825e469f287ee593b5da14` |
| [erkac/f5-irules](https://github.com/erkac/f5-irules) | `96ce76edde28e1295b5b50888cacaee149d48d29` |
| [f5devcentral/f5-agility-labs-irules](https://github.com/f5devcentral/f5-agility-labs-irules) | `2c2119606c6e039c5285184c7fc1f90d4b8cc07c` |
| [f5devcentral/irules-toolbox](https://github.com/f5devcentral/irules-toolbox) | `b8b13de8550effbfa06428cc79fa789d20ebe3c8` |
| [landro/TesTcl](https://github.com/landro/TesTcl) | `e31743809b976ba39da39138aeebf36f8d264fd9` |
| [megamattzilla/iRules](https://github.com/megamattzilla/iRules) | `e29ae97254f4d358ad3be5c6c4bacb156d51301f` |
| [pwhitef5/simple-sideband](https://github.com/pwhitef5/simple-sideband) | `95b13e0e323919330cabe1dcbba7bb966173b9cd` |
