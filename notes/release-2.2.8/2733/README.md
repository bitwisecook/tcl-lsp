# Completion in nested executable bodies

[#2733](https://github.com/bitwisecook/tcl-lsp/issues/2733) reported missing subcommand completion inside `set c [clock s]`, with the cursor just after `s`. The same-line and multiline examples, both screenshot transcriptions, the secondary `string` and `HTTP::` cases, and the inert-data and rebound-head controls are in [repros](repros). [Screenshot transcription](https://github.com/bitwisecook/tcl-lsp/issues/2733#issuecomment-7481097740)

The audit is checking the four remaining Tcl contexts from the 2.2.7 re-check. Each puts the cursor just after `le` in `string le` inside a procedure in `namespace eval`, a `switch` arm, a `catch` body or an `oo::class` method. The ordinary procedure and file-scope versions are controls. The five Tcl interpreters print `3` for each Tcl case that they support. Tcl 8.4 and 8.5 reject `oo::class`, and stock Tcl rejects the iRules `when` head. The completion expectations for those iRules files come from the iRules registry. [Tcl reference runs](tcl-reference.json)

The earlier #2768, #2770 and #2849 work is merged. GitHub lists no assignee and no open PR for the remaining contexts. The new issue worktree starts at `rust` `b58cd0e25`. [2.2.7 verification](https://github.com/bitwisecook/tcl-lsp/issues/2733#issuecomment-7621885015)
