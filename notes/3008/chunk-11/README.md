# Chunk 11 script and frame baseline

Fresh TclVM and standalone products at rust `fdeecbe762a4981629f829de5ce46744e757602c` ran archived controls in file and stdin mode on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The replay records stdout, stderr and process status for each run.

C95’s original command lookup and the stale-import control agree in both engines in all 40 comparisons. C122’s interpreter lookup agrees in TclVM in all ten. This validates the existing owners. No repair is needed for those archived cases.

The source/unknown fixture reproduces C96 and C171 in both runtimes across the five pinned releases. The C97 main script witness agrees in standalone and differs in TclVM. The script identity, direct source, method provenance and continued procedure controls confirm the remaining release and entry-mode distinctions. Controls that use newer commands can produce an expected refusal on older releases. See the raw rows for those differences.

The product branch is `codex/2.2.8-11-3008`.
