`p.py VER BUILD…` opens 25 programs in the language server, asks for the code actions at every diagnostic, word, line, bracket and brace, applies each one and runs the result with tclsh. The program must print the same as before. "Invert comparison" is left out, because it changes the meaning on purpose. The details are written to `/tmp/steward-wfix/BUILD-VER.txt`.

Counted as BAD but right: "Replace with ASCII equivalent" (8, the printed quotes change) and "Extract selection into proc" around a call of `v` or `app::run` (8, they print `info level`).

`../wclk/p.sh BUILD…` compares `clock` in `tclvm` with tclsh, with and without `TCL_LIBRARY`.
