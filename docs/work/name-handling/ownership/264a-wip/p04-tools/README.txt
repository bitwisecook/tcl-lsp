P04 (item 264a) resume kit. Scripts assume the scratchpad layout used in the session (SC path inside them); edit paths.
gen.py regenerates dest from src (destructive); tk.py enable/rm/list handles `#[cfg(any())] // P04-TODO` markers in unit_p04;
loop2.sh = cargo check + fixall.py (auto-marks failing tests/helpers TODO, using one error snapshot); delete_src.py removes from src
every test enabled in dest (or listed in del_reasons.tsv, minus hold.txt); cleanup_src.py drops empty test modules; rmunused.py removes unused helpers/imports from warnings.
Remaining work: tests still marked P04-TODO in tests/it_5/unit_p04 (their src originals remain). Held (src copy kept, dest rewritten, verify then delete from src):
bounds_checks::tests::the_step_runs_its_route, body_scans_are_command_structural.
