# #2992 on merged `ea9518b66e`

PR #3544 merged at `rust` `ea9518b66edb38d5e61cfd50f00a14c8c1ff35e5`. The server was built from a separate clean checkout of that commit in its own target folder (SHA-256 `7f81f412f1f7b8942a3205be956b8f8af69e8916f60ce1b9ffa74014acfe5316`).

`residuals/run-lsp.sh` sent the 24 saved requests for C202, C203, C209 and C210 with Tcl 9.0. Every answer is right. [Answers](residuals.tsv) · [Raw captures](residuals/)

- **C202**: definition, references and rename reach the call in the other file. With an explicit `-map`, a rename changes the declaration and the map target, and leaves the call, which uses the map's key.
- **C203**: the call in `main`, written before the ensemble, is a reference and is renamed.
- **C209**: the call in `tool::main` is a reference and is renamed, as in the global control.
- **C210**: an uncalled procedure that clears the exports no longer hides the call.
- A rename to `job`, outside `namespace export wo*`, is refused with the reason in C202 and C209.

The native outcomes were not run again: [the recorded ones](../residuals/native-results.json) are Tcl's own.

#3539 keeps one gap: a call inside a procedure body, when the file that sources it creates the ensemble.
