### fx4: 46 fixtures, classification vs same-release tclsh

| dialect | binary | TP | TN | FP | FN | IND |
|---|---|---:|---:|---:|---:|---:|
| tcl8.6 | base0 | 9 | 35 | 2 | 0 | 0 |
| tcl8.6 | base | 9 | 18 | 19 | 0 | 0 |
| tcl8.6 | fixed | 9 | 37 | 0 | 0 | 0 |

Classification changes (count over all dialect x fixture):

- base->fixed: FP -> TN: 19
- base0->base: TN -> FP: 17
- base0->fixed: FP -> TN: 2

Same class but different W210 set: {'base->fixed': 3, 'base0->base': 5}
