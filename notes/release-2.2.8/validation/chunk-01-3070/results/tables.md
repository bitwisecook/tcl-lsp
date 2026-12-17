### Diagnostics per site (W138 under tcl8.4+tcl8.5, CLI) by family: TP|TN|FP|FN|IND
family | fixed | baseline
---|---|---
A import basics | 34 | 36 | 10 | 0 | 0 | 34 | 6 | 40 | 0 | 0
B export/re-export | 12 | 6 | 6 | 0 | 0 | 12 | 0 | 12 | 0 | 0
C source mutation/chains | 48 | 90 | 8 | 2 | 0 | 48 | 38 | 60 | 2 | 0
D forget | 18 | 16 | 0 | 0 | 0 | 18 | 2 | 14 | 0 | 0
E namespace delete | 46 | 32 | 0 | 10 | 0 | 50 | 6 | 26 | 6 | 0
F namespace path | 11 | 3 | 4 | 0 | 8 | 11 | 1 | 6 | 0 | 8
G origin/info commands | 4 | 12 | 0 | 0 | 2 | 4 | 0 | 12 | 0 | 2
H ensembles | 12 | 3 | 0 | 0 | 3 | 12 | 0 | 3 | 0 | 3
I qualified rename (nav) | 6 | 2 | 0 | 0 | 0 | 6 | 2 | 0 | 0 | 0
J composition/control flow | 40 | 42 | 22 | 2 | 2 | 42 | 12 | 52 | 0 | 2
**all** | 231 | 242 | 50 | 14 | 15 | 237 | 67 | 225 | 8 | 15

### W138 on tcl8.6/9.0/9.1 (must be absent): CLI sites flagged
fixed: 0
base: 0

### W123 (CLI, unqualified call sites, all profiles) TP|TN|FP|FN|IND
fixed: 115 | 1407 | 0 | 155 | 33
base: 115 | 1407 | 0 | 155 | 33

### Settled LSP (tcl8.5), W138 / W123
W138 fixed: 116 | 124 | 26 | 7 | 3
W138 base: 118 | 37 | 113 | 5 | 3
W123 fixed: 23 | 284 | 0 | 31 | 4
W123 base: 23 | 284 | 0 | 31 | 4

### Fixed vs baseline per (site,profile,source): improved=271 regressed=17
regressed cli e13-delete-in-proc-called: 2 (profiles/sites)
regressed cli e15-delete-conditional-true: 2 (profiles/sites)
regressed cli e17-delete-conditional-dynamic: 2 (profiles/sites)
regressed cli e18-delete-catch: 2 (profiles/sites)
regressed cli e25-delete-var-arg: 2 (profiles/sites)
regressed cli j04-proc-body-site-delete-between: 2 (profiles/sites)
regressed lsp e13-delete-in-proc-called: 1 (profiles/sites)
regressed lsp e15-delete-conditional-true: 1 (profiles/sites)
regressed lsp e17-delete-conditional-dynamic: 1 (profiles/sites)
regressed lsp e18-delete-catch: 1 (profiles/sites)
regressed lsp e25-delete-var-arg: 1 (profiles/sites)
improved fixtures (cli, tcl8.5): 79

### Navigation (tcl8.5, LSP hover+definition at each site that has a tclsh ground truth) 
fixed: sites=358 def_ok=276 hover_ok=271 both_ok=260
base: sites=358 def_ok=276 hover_ok=250 both_ok=239
nav improved(def or hover): 21; regressed: 0
expected=proc: fixed both_ok=147/164, base both_ok=126/164
expected=builtin: fixed both_ok=74/123, base both_ok=74/123
expected=none: fixed both_ok=39/71, base both_ok=39/71