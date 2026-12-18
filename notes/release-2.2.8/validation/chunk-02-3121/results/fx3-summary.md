### fx3: 612 fixtures, classification vs same-release tclsh

| dialect | binary | TP | TN | FP | FN | IND |
|---|---|---:|---:|---:|---:|---:|
| tcl8.4 | base0 | 132 | 252 | 0 | 68 | 160 |
| tcl8.4 | base | 132 | 172 | 80 | 68 | 160 |
| tcl8.4 | fixed | 126 | 252 | 0 | 74 | 160 |
| tcl8.6 | base0 | 148 | 455 | 0 | 6 | 3 |
| tcl8.6 | base | 147 | 309 | 146 | 7 | 3 |
| tcl8.6 | fixed | 137 | 455 | 0 | 17 | 3 |

Classification changes (count over all dialect x fixture):

- base->fixed: FN-wrongname -> FN: 31
- base->fixed: FP -> TN: 226
- base->fixed: TP -> FN: 16
- base0->base: FN -> FN-wrongname: 30
- base0->base: TN -> FP: 226
- base0->base: TP -> FN-wrongname: 1
- base0->fixed: TP -> FN: 17

Same class but different W210 set: {'base->fixed': 36, 'base0->base': 40}
