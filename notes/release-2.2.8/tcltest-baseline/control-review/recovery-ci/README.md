# VS Code recovery check on the superseded PR head

The VS Code extension partition on `9a2b827` reported `[W211,E203]`
for the first well-formed replacement `set x ""`. The immediately
preceding fixture is `set x {hello\nworld\n`, where those two
diagnostics are expected. The test waits for the next diagnostics
event for a reused URI.

Fresh settled LSP probes on the reviewed compiler `19a036f` reproduce
the two codes only on the malformed file. A separate LSP session opens
the malformed document at version 1 and sends full-text changes for all
four valid replacements at versions 2–5. Every settled publication
matches the requested version, and the recovery error clears on each
replacement. These results are consistent with an earlier publication
reaching the VS Code assertion. The synced guarded-loop head gets its
own required CI run.

[CI job](https://github.com/bitwisecook/tcl-lsp/actions/runs/49892956396/job/153785714915) ·
[Failure excerpt](ci-excerpt.log) · [Fresh malformed probe](preceding.json) ·
[Fresh valid probe](well-formed.json) · [Versioned publications](versioned.json)
