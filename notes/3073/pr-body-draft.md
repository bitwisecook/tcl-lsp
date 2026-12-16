Refs #3073 (C258).

Tcl rejects repeated evaluation attempts after an idle interpreter receives `interp cancel -unwind`. The two runtimes now clear an unwind at the completion of an evaluation that actually started. An evaluation rejected at entry leaves the unwind in force. TclVM checks cancellation before dispatching a resolved hidden command.

The three shared file and stdin fixtures cover the validator's idle and result-word cases, valid hidden commands, and the existing reset when an ancestor evaluates. The plain request still applies once, and an unwind of a running evaluation clears on exit.

[Fail-first controls and fresh comparison](https://github.com/bitwisecook/tcl-lsp/tree/codex/audit-checkpoint-166b8926/notes/3073)
