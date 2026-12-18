### fx: 514 fixtures, classification vs same-release tclsh

| dialect | binary | TP | TN | FP | FN | IND |
|---|---|---:|---:|---:|---:|---:|
| tcl8.4 | base0 | 101 | 173 | 72 | 104 | 64 |
| tcl8.4 | base | 141 | 187 | 58 | 64 | 64 |
| tcl8.4 | fixed | 141 | 189 | 56 | 64 | 64 |
| tcl8.5 | base0 | 94 | 212 | 80 | 116 | 12 |
| tcl8.5 | base | 129 | 227 | 65 | 81 | 12 |
| tcl8.5 | fixed | 129 | 229 | 63 | 81 | 12 |
| tcl8.6 | base0 | 96 | 218 | 80 | 118 | 2 |
| tcl8.6 | base | 131 | 233 | 65 | 83 | 2 |
| tcl8.6 | fixed | 131 | 235 | 63 | 83 | 2 |
| tcl9.0 | base0 | 96 | 218 | 80 | 118 | 2 |
| tcl9.0 | base | 131 | 233 | 65 | 83 | 2 |
| tcl9.0 | fixed | 131 | 235 | 63 | 83 | 2 |
| tcl9.1 | base0 | 96 | 218 | 80 | 118 | 2 |
| tcl9.1 | base | 131 | 233 | 65 | 83 | 2 |
| tcl9.1 | fixed | 131 | 235 | 63 | 83 | 2 |

Classification changes (count over all dialect x fixture):

- base->fixed: FP -> TN: 10
- base0->base: FN -> TP: 170
- base0->base: FN-wrongname -> TP: 10
- base0->base: FP -> TN: 74
- base0->fixed: FN -> TP: 170
- base0->fixed: FN-wrongname -> TP: 10
- base0->fixed: FP -> TN: 84

Same class but different W210 set: {'base0->base': 27, 'base0->fixed': 17}
