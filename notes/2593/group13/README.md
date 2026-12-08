# #2593 — group 13

Replay of a `tcl report` bundle changes a load-tree target that lies outside the
workspace: the report records it relative to the workspace (`../../../../../outside/external.tcl`),
the replay (run from `temp_dir()/tcl-report-replay-*/workspace`) re-renders it relative to its
own temp workspace, so `tcl report --replay` reports a difference and exits 1.

Reproduced on bin-base (efecd7a4) by `repro.sh` (see before.txt):

| case | how the outside file is reached | replay |
|------|----------------------------------|--------|
| autoload | `lappend auto_path <outside>` + tclIndex | exit 1, target differs |
| abs | `source <absolute outside path>` | exit 1, target differs |
| local | workspace-local tclIndex | exit 0, no differences |

The VS Code bundle (commands.test.ts) is checked against the CLI bundle in CI partition 3.
