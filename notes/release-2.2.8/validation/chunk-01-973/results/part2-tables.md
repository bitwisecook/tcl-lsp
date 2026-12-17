## Diagnostic scoring (W123 per marked call site vs tclsh)

fixtures: 274  sites: 575  raw errors: 0

### tcl8.6 / cli

| binary | TP | TN | FP | FN | (FN by design) | IND | IND-warned | IND-silent |
|---|---|---|---|---|---|---|---|---|
| fixed | 155 | 298 | 6 | 103 | 21 | 13 | 7 | 6 |
| base | 106 | 298 | 6 | 152 | 22 | 13 | 7 | 6 |

### tcl8.6 / lsp

| binary | TP | TN | FP | FN | (FN by design) | IND | IND-warned | IND-silent |
|---|---|---|---|---|---|---|---|---|
| fixed | 155 | 298 | 6 | 103 | 21 | 13 | 7 | 6 |
| base | 90 | 300 | 4 | 168 | 24 | 13 | 7 | 6 |

### tcl9.1 / cli

| binary | TP | TN | FP | FN | (FN by design) | IND | IND-warned | IND-silent |
|---|---|---|---|---|---|---|---|---|
| fixed | 155 | 298 | 6 | 103 | 21 | 13 | 7 | 6 |
| base | 106 | 298 | 6 | 152 | 22 | 13 | 7 | 6 |

### tcl9.1 / lsp

| binary | TP | TN | FP | FN | (FN by design) | IND | IND-warned | IND-silent |
|---|---|---|---|---|---|---|---|---|
| fixed | 155 | 298 | 6 | 103 | 21 | 13 | 7 | 6 |
| base | 90 | 300 | 4 | 168 | 24 | 13 | 7 | 6 |

### Per family (tcl8.6, LSP; fixed / base)

| family | sites | fixed TP/TN/FP/FN(bd)/IND | base TP/TN/FP/FN(bd)/IND |
|---|---|---|---|
| A-basic | 72 | 10/50/0/12(0)/0 | 0/50/0/22(0)/0 |
| A0-norecreate | 50 | 10/28/0/12(0)/0 | 6/28/0/16(0)/0 |
| B-context | 102 | 16/60/1/25(21)/0 | 12/61/0/29(24)/0 |
| C-callform | 76 | 33/36/0/7(0)/0 | 30/36/0/10(0)/0 |
| D-names | 60 | 16/25/0/18(0)/1 | 8/25/0/26(0)/1 |
| E-recreate | 68 | 22/40/0/6(0)/0 | 1/40/0/27(0)/0 |
| F-chain | 57 | 22/25/3/4(0)/3 | 10/26/2/16(0)/3 |
| G-guards | 15 | 2/5/0/0(0)/8 | 1/5/0/1(0)/8 |
| H-misc | 51 | 17/20/2/11(0)/1 | 16/20/2/12(0)/1 |
| I-multidoc | 24 | 7/9/0/8(0)/0 | 6/9/0/9(0)/0 |

### Supplement: sites where tclsh fails (FAIL) - W123, W128 or either, by binary (LSP)

| profile | binary | FAIL sites | W123 | W128 | W123 or W128 | neither |
|---|---|---|---|---|---|---|
| tcl8.6 | fixed | 258 | 155 | 123 | 180 | 78 |
| tcl8.6 | base | 258 | 90 | 123 | 174 | 84 |
| tcl9.1 | fixed | 258 | 155 | 123 | 180 | 78 |
| tcl9.1 | base | 258 | 90 | 123 | 174 | 84 |

### CLI vs settled LSP agreement (all diagnostics, per fixture/profile/binary)

- fixed: 548/548 fixture-runs agree (CLI == settled LSP, every code/position)
- base: 516/548 fixture-runs agree (CLI == settled LSP, every code/position)
- total 1064/1096. Disagreements listed below (all are base binary: the original CLI/LSP split).
- ('A0_alias_abs', 'tcl8.6', 'base', [('main.tcl', 'W123', 6, 11)])
- ('A0_alias_abs', 'tcl9.1', 'base', [('main.tcl', 'W123', 6, 11)])
- ('A0_alias_aliasdel', 'tcl8.6', 'base', [('main.tcl', 'W123', 6, 11)])
- ('A0_alias_aliasdel', 'tcl9.1', 'base', [('main.tcl', 'W123', 6, 11)])
- ('A0_alias_del', 'tcl8.6', 'base', [('main.tcl', 'W123', 6, 11)])
- ('A0_alias_del', 'tcl9.1', 'base', [('main.tcl', 'W123', 6, 11)])
- ('A0_alias_ren', 'tcl8.6', 'base', [('main.tcl', 'W123', 7, 11)])
- ('A0_alias_ren', 'tcl9.1', 'base', [('main.tcl', 'W123', 7, 11)])
- ('B_catch_alias_aliasdel', 'tcl8.6', 'base', [('main.tcl', 'W123', 8, 11)])
- ('B_catch_alias_aliasdel', 'tcl9.1', 'base', [('main.tcl', 'W123', 8, 11)])
- ('B_eval_alias_aliasdel', 'tcl8.6', 'base', [('main.tcl', 'W123', 8, 11)])
- ('B_eval_alias_aliasdel', 'tcl9.1', 'base', [('main.tcl', 'W123', 8, 11)])
- ('B_if0_alias_aliasdel', 'tcl8.6', 'base', [('main.tcl', 'W123', 8, 11)])
- ('B_if0_alias_aliasdel', 'tcl9.1', 'base', [('main.tcl', 'W123', 8, 11)])
- ('B_if1_alias_aliasdel', 'tcl8.6', 'base', [('main.tcl', 'W123', 8, 11)])
- ('B_if1_alias_aliasdel', 'tcl9.1', 'base', [('main.tcl', 'W123', 8, 11)])
- ('F_abc', 'tcl8.6', 'base', [('main.tcl', 'W123', 6, 11)])
- ('F_abc', 'tcl9.1', 'base', [('main.tcl', 'W123', 6, 11)])
- ('F_alias_chain', 'tcl8.6', 'base', [('main.tcl', 'W123', 5, 11), ('main.tcl', 'W123', 8, 11)])
- ('F_alias_chain', 'tcl9.1', 'base', [('main.tcl', 'W123', 5, 11), ('main.tcl', 'W123', 8, 11)])
- ('F_alias_over_alias', 'tcl8.6', 'base', [('main.tcl', 'W123', 6, 11)])
- ('F_alias_over_alias', 'tcl9.1', 'base', [('main.tcl', 'W123', 6, 11)])
- ('F_back', 'tcl8.6', 'base', [('main.tcl', 'W123', 6, 11)])
- ('F_back', 'tcl9.1', 'base', [('main.tcl', 'W123', 6, 11)])
- ('F_chain_then_delete_last', 'tcl8.6', 'base', [('main.tcl', 'W123', 7, 11), ('main.tcl', 'W123', 8, 11)])
- ('F_chain_then_delete_last', 'tcl9.1', 'base', [('main.tcl', 'W123', 7, 11), ('main.tcl', 'W123', 8, 11)])
- ('F_rename_to_self', 'tcl8.6', 'base', [('main.tcl', 'W123', 4, 11)])
- ('F_rename_to_self', 'tcl9.1', 'base', [('main.tcl', 'W123', 4, 11)])
- ('F_swap', 'tcl8.6', 'base', [('main.tcl', 'W123', 9, 13)])
- ('F_swap', 'tcl9.1', 'base', [('main.tcl', 'W123', 9, 13)])
- ('F_swap_delete_tmp', 'tcl8.6', 'base', [('main.tcl', 'W123', 7, 13)])
- ('F_swap_delete_tmp', 'tcl9.1', 'base', [('main.tcl', 'W123', 7, 13)])

### Site-level change fixed vs baseline (W123, tclsh truth)

- base FN -> fixed TP (cli): 98
- base FN -> fixed TP (lsp): 130
- base TN -> fixed FP (lsp): 4

## Navigation (LSP, per marked call site)

Expectation: at a call tclsh rejects (retired name) definition is empty; hover is empty unless a later declaration of the same file exists (the PR leaves the lenient declaration-after-call lookup unchanged); references must not list a declaration when no later declaration exists. At a live call with a tagged declaration, definition is exactly that declaration and hover is non-empty; references should include the declaration.

| check | profile | fixed ok/total | base ok/total | fixed->base regressions (base ok, fixed bad) | improvements (base bad, fixed ok) |
|---|---|---|---|---|---|
| def at retired call (expect none) | tcl8.6 | 188/258 | 46/258 | 0 | 142 |
| def at retired call (expect none) | tcl9.1 | 188/258 | 46/258 | 0 | 142 |
| hover at retired call, no later decl (expect none) | tcl8.6 | 135/207 | 36/207 | 0 | 99 |
| hover at retired call, no later decl (expect none) | tcl9.1 | 135/207 | 36/207 | 0 | 99 |
| hover at retired call, later decl exists (lenient; info) | tcl8.6 | 17/51 | 11/51 | 0 | 6 |
| hover at retired call, later decl exists (lenient; info) | tcl9.1 | 17/51 | 11/51 | 0 | 6 |
| refs at retired call, no later decl: no stale declaration | tcl8.6 | 136/207 | 31/207 | 0 | 105 |
| refs at retired call, no later decl: no stale declaration | tcl9.1 | 136/207 | 31/207 | 0 | 105 |
| def at live call = tagged declaration | tcl8.6 | 198/260 | 200/260 | 3 | 1 |
| def at live call = tagged declaration | tcl9.1 | 198/260 | 200/260 | 3 | 1 |
| hover at live call non-empty | tcl8.6 | 230/260 | 234/260 | 4 | 0 |
| hover at live call non-empty | tcl9.1 | 230/260 | 234/260 | 4 | 0 |
| refs at live call include the declaration | tcl8.6 | 195/260 | 202/260 | 8 | 1 |
| refs at live call include the declaration | tcl9.1 | 195/260 | 202/260 | 8 | 1 |