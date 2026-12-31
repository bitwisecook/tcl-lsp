# Replay of #3702 to #3715 and #3735 on `rust` 63039a618b

Fresh build of 63039a618bc4c813190d96f26b2e935ff3aa29f2 on Rust 1.101.0. 162 programs (`issues.py`), each edit applied through the language server, program run before and after on tclsh 8.6, 9.0 and 9.1. Control: v2.2.7.

| Issue | Result |
| --- | --- |
| #3702 #3703 #3704 #3706 #3707 #3708 #3710 #3711 #3712 #3714 #3715 #3735 | clean |
| #3705 | clean; S100 stays visible in the issue's own example (command in the middle of a continued line) |
| #3709 | examples clean; left: a variable set at the end of a loop body and read in the next round (`loops.py` lp_03, lp_04, lp_06); `{$z}` in an expression (i3707_05) |
| #3713 | example clean; left: bodies with `namespace current`, `namespace which`, relative `namespace eval`, `proc` (i3713_07, ns_02, ns_03, ns_06) |

The leftovers are also in v2.2.7. Other listed changes are meant: "Invert comparison" and typographic to ASCII quotes.

Earlier sets on the same build: `op.py` 3,833 results on 8.6 and on 9.0, none wrong; `run/wfix` 18 differ on each, the accepted ones.

Run: `bash run.sh NAME SERVER 8.6 tcl8.6`, then `python3 summary.py /tmp/qf/NAME.jsonl`; `own.py SERVER LANG` prints the edits for the issues' examples; `mcp.py TCL-MCP` tests `brace_expr`; `dg.py` the data-group action; `w304.tcl` with `tcl diag --dialect`.
