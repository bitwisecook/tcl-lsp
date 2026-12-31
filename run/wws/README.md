# A folder of separate scripts as one workspace

    cd run/wws; OUT=out.tsv python3 ws.py DIR 400 NEW OLD

Opens DIR as one workspace, asks each build for a rename of up to 400 names of
procedures and methods, and counts what NEW refuses and OLD renames, by reason,
and whether the named place is in another file. It does not check that a rename
is right. `sys.path` names the folder of `wlsp/lsp.py`: change it if the sets
are elsewhere, and put `tcl-lsp-server-NEW` where that file looks for it.

`vscode-fixture.tsv`: the 234 places of `editors/vscode/testFixture` at
d45f85a8c0, with the answers of `f10` (d45f85a8c0) and `j9` (00349056b5).
Lines count from 1, columns from 0.
