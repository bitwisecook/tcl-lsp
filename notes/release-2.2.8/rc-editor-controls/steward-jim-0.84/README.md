# #2166 Jim oracle smoke replay

On 20 December 2026 the steward ran the archived two-word static-procedure and shebang controls on upstream Jim Tcl 0.84 at `d5243a25c488dfe751ef218828f13516e04ea2ba`. Both exited zero and printed `1` and `2` on successive lines. [Explicit script stdout](explicit-native.stdout) [Shebang script stdout](shebang-native.stdout)

The debug CLI and LSP from clean merged `rust` `fdeecbe76` agreed on three product pairs. Explicit Jim selection and automatic shebang detection were clear, while the plain Tcl 8.6 control retained E003. CLI probes used `--require-fresh --show-suppressed` and the LSP probes used `--require-fresh --settle` with separate fixture workspaces. [Product results](results.json)

This check covers the archived statics and shebang controls. Replay the full reporter fixture with the final RC.
