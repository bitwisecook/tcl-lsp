# What a body returns: 221 programs

Every program runs in tclsh 8.6 and 9.0. All but a few end in an object of class `B`.

- `python3 retgen.py SERVER 8.6`: renames each method at each place; the aim is no `BREAK`. `TWO=1` puts the classes in `lib.tcl` and the calls in `main.tcl`. `J=4` sets the number of processes. About 40 seconds.
- `python3 warn.py TCL`: every W308 it prints is false. No output is good.
- `WRET=.../run/wret python3 wretgen.py SERVER 8.6` runs the steward's set the same way.
- `WRET=.../run/wret python3 wret2gen.py SERVER 8.6` runs the steward's second set (`progs2.py`). `SET=wretgen` or `SET=wret2gen` makes `warn.py` use one of those two.

`PROBE` names the folder of the `tcl-probe` skill (default `/home/user/tcl-lsp/.claude/skills/tcl-probe`).
