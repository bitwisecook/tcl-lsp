# Scripts for the language server and whole runs

Copies of the steward's scripts from `/tmp/steward-*` on `dev`, last used for the 2.2.8 candidate 171cd3f041. They read the programs `tcl-NAME` and `lsp-NAME` from a `bin` folder and take NAME as argument.

- `hang.py`, `hang2.py`, `cw.py`, `idle.py`, `slowq2.py`, `req.py`: answers after an edit, after closing a file, and processor time
- `ren.py`, `ed.py`, `ws2.py`, `t.py`: renames and edits in a file or folder, run before and after
- `rf.py`: range formatting; `first2.py`, `five.py`, `l.py`: first answers and long lines
- `allw.py`: every warning over Tcllib, two versions
- `full.sh`, `m32.sh`, `p12.sh`: the whole run; `rcprep.sh`, `rcrun2.sh`: build and replay of a release candidate

`../rep12` applies every quick fix and refactoring and runs the program; `../rep13` holds the programs for W210 after `scan` and `regexp`, and `tw.py`, which compares W210 over test files.
