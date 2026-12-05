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
  configured generic variable patterns.
- Compiler findings carry a library-owned payload in the generic envelope.
  The IDE adapter validates the typed iRules payload and projects its existing
  JSON fields.
- The diagnostic emission and retired API gates follow the moved rule owners.

The concurrent item 258 landed at `9ea9ba123` while this change was in progress.
The merge keeps the unit extraction and uses its `tcl-unit` API from the domain
rules. The integration suite is still named `tcl-compiler-it`.

## Checks

The required acceptance checks are pending. The public comparison corpus was
fetched with `scripts/dev/fetch-irules-corpus.sh`. It includes nine repositories,
208 native source files and 386 files with an event signature.
