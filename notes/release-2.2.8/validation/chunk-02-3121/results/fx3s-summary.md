### fx3s: 204 fixtures, classification vs same-release tclsh

| dialect | binary | TP | TN | FP | FN | IND |
|---|---|---:|---:|---:|---:|---:|
| tcl8.5 | base0 | 52 | 141 | 0 | 0 | 11 |
| tcl8.5 | base | 51 | 111 | 30 | 1 | 11 |
| tcl8.5 | fixed | 48 | 141 | 0 | 4 | 11 |
| tcl9.0 | base0 | 52 | 151 | 0 | 0 | 1 |
| tcl9.0 | base | 51 | 121 | 30 | 1 | 1 |
| tcl9.0 | fixed | 48 | 151 | 0 | 4 | 1 |
| tcl9.1 | base0 | 52 | 151 | 0 | 0 | 1 |
| tcl9.1 | base | 51 | 121 | 30 | 1 | 1 |
| tcl9.1 | fixed | 48 | 151 | 0 | 4 | 1 |

Classification changes (count over all dialect x fixture):

- base->fixed: FN-wrongname -> FN: 3
- base->fixed: FP -> TN: 90
- base->fixed: TP -> FN: 9
- base0->base: TN -> FP: 90
- base0->base: TP -> FN-wrongname: 3
- base0->fixed: TP -> FN: 12

Same class but different W210 set: {'base->fixed': 9, 'base0->base': 12}
