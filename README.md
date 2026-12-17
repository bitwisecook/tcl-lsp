# Tcl-LSP audit checkpoint

This checkpoint preserves the audit since v2.2.5. The first set of archived worktree drafts used 4df95ee01adcd2c78ed958e38920a3589f406b01 on `rust`. The current checklist includes issues filed after that checkpoint and records each verified merge separately.

- [CONTINUE.md](CONTINUE.md) is the prompt and checklist for the next session.
- [TODO.md](TODO.md) records each issue and the findings from the audit.
- The [live GitHub issue queue](current-open.tsv) lists all 140 open issues at the 17 December 2026 16:45Z check. The [audit issue snapshot](notes/github-state.tsv) records GitHub state, closure reasons and labels alongside the audit status for the tracked scope. The [GitHub handoff index](notes/github-updates.md) links to the issue updates.
- worktrees.tsv records the base for each of the 54 worktree diffs.
- patches/ preserves candidate and test-first patches, including alternative drafts.
- [notes/](notes/) contains validation and ownership records, including the [earlier audit notes](notes/earlier-audit/README.md).

To reconstruct a worktree draft, check out the base SHA from worktrees.tsv in a new branch and use git apply --check on its named patch before applying. Drafts created against the same source can overlap. Use TODO.md to check the validation status before submitting a fix. Standalone performance changes are queued after correctness.

The Tcl runtimes and executables, local tool state, credentials, and full test logs are kept out of this checkpoint. The excluded #2559 work is outside this audit.
