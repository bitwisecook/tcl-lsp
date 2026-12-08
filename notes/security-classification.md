# Security classification in the Tcl-LSP issue audit

The active work is local compiler and language-server correctness. The repros use fixed Tcl files, the shipped local CLI or an isolated language-server session, and reference Tcl interpreters. They verify syntax, diagnostic positions, generated code, output and exit status.

| Issue | Observed behaviour | Classification |
| --- | --- | --- |
| #2291 | TclVM returned the source spelling of an escape where C Tcl returns the decoded character. | Bytecode correctness |
| #2425 | The optimiser used the wrong command-substitution boundary and changed the output or emitted invalid Tcl. | Optimiser correctness |
| #2417 | A procedure named `top` shared a lookup key with the synthetic script unit and triggered an SSA lookup panic. | Compiler reliability |
| #2288 and C13 | Tk `bind` accepts a leading `+` modifier on its script argument. A generic exemption also suppressed a diagnostic for ordinary `eval`. | Diagnostic correctness |

The previous tracker wording “security intake only” applied to three issues assigned to another chat. #2715 requests display of vendor advisory metadata. #2720 requests authentication for an optional HTTP MCP transport. #2729 requests request validation for an optional report web server. Those descriptions explain their existing `security` labels. The wording was too broad and has been replaced with each issue’s actual feature area.

Two in-scope issues have separately stated security contracts. #2299 concerns which registry hooks an override can change under the project’s configured security floor. #2331 concerns whether the sandbox reports and enforces its configured confinement. Those issue descriptions and labels are evidence about those features. The current return-word and optimiser fixes exercise Tcl language semantics on the maintainer’s own code.

The audit and tool records reviewed here contain no security-related rejection for #2291 or #2425. #2291 passed regular build and CI gates. #2425’s pre-fix test failed at the expected source comparison, where the optimiser produced `x1b}]y` instead of `x3y`. The records support no further attribution for the security concern.

[Return-word PR](https://github.com/bitwisecook/tcl-lsp/pull/2772) · [Optimiser report](https://github.com/bitwisecook/tcl-lsp/issues/2425) · [Registry floor report](https://github.com/bitwisecook/tcl-lsp/issues/2299) · [Sandbox report](https://github.com/bitwisecook/tcl-lsp/issues/2331)
