### All rows (per target x dialect)

| surface | dialect | rows | TP | TN | FP | FP stray | FN | IND |
|---|---|---|---|---|---|---|---|---|
| fixed | 8.4 | 375 | 125 | 117 | 72 | 13 | 55 | 6 |
| fixed | 8.5 | 375 | 123 | 131 | 60 | 13 | 55 | 6 |
| fixed | 8.6 | 375 | 123 | 137 | 54 | 13 | 55 | 6 |
| fixed | 9.0 | 375 | 123 | 137 | 54 | 13 | 55 | 6 |
| fixed | 9.1 | 375 | 123 | 137 | 54 | 13 | 55 | 6 |
| fixed | ALL | 1875 | 617 | 659 | 294 | 65 | 275 | 30 |
| base | 8.4 | 375 | 64 | 166 | 23 | 10 | 116 | 6 |
| base | 8.5 | 375 | 64 | 168 | 23 | 10 | 114 | 6 |
| base | 8.6 | 375 | 64 | 168 | 23 | 10 | 114 | 6 |
| base | 9.0 | 375 | 64 | 168 | 23 | 10 | 114 | 6 |
| base | 9.1 | 375 | 64 | 168 | 23 | 10 | 114 | 6 |
| base | ALL | 1875 | 320 | 838 | 115 | 50 | 572 | 30 |
| pre3072 | 8.4 | 375 | 63 | 166 | 23 | 10 | 117 | 6 |
| pre3072 | 8.5 | 375 | 63 | 168 | 23 | 10 | 115 | 6 |
| pre3072 | 8.6 | 375 | 63 | 168 | 23 | 10 | 115 | 6 |
| pre3072 | 9.0 | 375 | 63 | 168 | 23 | 10 | 115 | 6 |
| pre3072 | 9.1 | 375 | 63 | 168 | 23 | 10 | 115 | 6 |
| pre3072 | ALL | 1875 | 315 | 838 | 115 | 50 | 577 | 30 |
| lsp | 8.6 | 375 | 123 | 136 | 55 | 13 | 55 | 6 |
| lsp | 9.1 | 375 | 123 | 136 | 55 | 13 | 55 | 6 |
| lsp | ALL (8.6+9.1) | 750 | 246 | 272 | 110 | 26 | 110 | 12 |

### In-scope rows only (shapes #3066 claims)

| surface | dialect | rows | TP | TN | FP | FP stray | FN | IND |
|---|---|---|---|---|---|---|---|---|
| fixed | 8.6 | 364 | 122 | 137 | 54 | 13 | 45 | 6 |
| fixed | 9.1 | 364 | 122 | 137 | 54 | 13 | 45 | 6 |
| fixed | ALL | 1820 | 612 | 659 | 294 | 65 | 225 | 30 |
| base | 8.6 | 364 | 62 | 168 | 23 | 10 | 105 | 6 |
| base | 9.1 | 364 | 62 | 168 | 23 | 10 | 105 | 6 |
| base | ALL | 1820 | 310 | 838 | 115 | 50 | 527 | 30 |
| pre3072 | 8.6 | 364 | 61 | 168 | 23 | 10 | 106 | 6 |
| pre3072 | 9.1 | 364 | 61 | 168 | 23 | 10 | 106 | 6 |
| pre3072 | ALL | 1820 | 305 | 838 | 115 | 50 | 532 | 30 |
| lsp | 8.6 | 364 | 122 | 136 | 55 | 13 | 45 | 6 |
| lsp | 9.1 | 364 | 122 | 136 | 55 | 13 | 45 | 6 |
| lsp | ALL (8.6+9.1) | 728 | 244 | 272 | 110 | 26 | 90 | 12 |

### Fixed binary by fixture group, tcl8.6 (in-scope rows)

| group | meaning | rows | TP | TN | FP | stray FP | FN | IND |
|---|---|---|---|---|---|---|---|---|
| c | core phases/options/eager | 128 | 67 | 31 | 13 | 0 | 13 | 4 |
| s | structural wrappers | 50 | 16 | 19 | 5 | 4 | 8 | 2 |
| a | alias/rename/import | 14 | 6 | 1 | 5 | 0 | 2 | 0 |
| u | user proc test | 12 | 4 | 1 | 7 | 0 | 0 | 0 |
| m | misc | 41 | 25 | 12 | 0 | 1 | 4 | 0 |
| e | eager read of set var | 32 | 0 | 21 | 11 | 1 | 0 | 0 |
| b | setters inside scripts | 65 | 0 | 52 | 13 | 0 | 0 | 0 |
| x | later set / catch | 22 | 4 | 0 | 0 | 7 | 18 | 0 |

### Fixed binary by spelling, tcl8.6 (in-scope rows)

| spelling | rows | TP | TN | FP | stray FP | FN | IND |
|---|---|---|---|---|---|---|---|
| glob | 171 | 52 | 66 | 31 | 7 | 19 | 3 |
| one | 25 | 11 | 7 | 4 | 1 | 3 | 0 |
| rel | 9 | 4 | 3 | 0 | 1 | 2 | 0 |
| qual | 150 | 51 | 58 | 19 | 3 | 19 | 3 |
| qrel | 9 | 4 | 3 | 0 | 1 | 2 | 0 |

Transitions base -> fixed at tcl8.6 (rows): silent->FP 43; reported->missed 12; FN->TP 71; FP->TN 12

Transitions base -> fixed at tcl9.1 (rows): silent->FP 43; reported->missed 12; FN->TP 71; FP->TN 12

### TP anchor accuracy (exact line:col of the read, columns in characters)

| surface | TP rows | exact anchor | anchor on wrong column/line |
|---|---|---|---|
| fixed | 617 | 612 | 5 |
| base | 320 | 40 | 280 |
| pre3072 | 315 | 40 | 275 |
| lsp | 246 | 244 | 2 |

Fixed TP rows with a wrong anchor (tcl8.6): a06_dynamic_command_name_qual [[3, 1]] vs 3:26

CLI(fixed) vs settled LSP disagreements on target rows (tcl8.6, tcl9.1): 2 [('s10_in_proc_local_set_glob', '8.6', [], [[4, 28]]), ('s10_in_proc_local_set_glob', '9.1', [], [[4, 28]])]

CLI vs LSP stray W210 disagreements: 0

Suppressed W210 rows (fixed CLI, --show-suppressed): 0

Generator-intent vs tclsh mismatches (intent only; scoring uses tclsh): [('c34_incr_unset', '8.5'), ('c34_incr_unset', '8.6'), ('c34_incr_unset', '9.0'), ('c34_incr_unset', '9.1')]

### Part 1

rows 100; fixture sha matches 100; CLI == receipt 100; LSP == receipt 100; CLI == LSP 100; suppressed W210 0; settled 100
