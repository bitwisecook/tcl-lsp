### fx2: 477 fixtures, classification vs same-release tclsh

| dialect | binary | TP | TN | FP | FN | IND |
|---|---|---:|---:|---:|---:|---:|
| tcl8.4 | base0 | 0 | 364 | 0 | 9 | 104 |
| tcl8.4 | base | 0 | 316 | 48 | 9 | 104 |
| tcl8.4 | fixed | 0 | 364 | 0 | 9 | 104 |
| tcl8.5 | base0 | 0 | 417 | 0 | 0 | 60 |
| tcl8.5 | base | 0 | 369 | 48 | 0 | 60 |
| tcl8.5 | fixed | 0 | 417 | 0 | 0 | 60 |
| tcl8.6 | base0 | 0 | 424 | 0 | 0 | 53 |
| tcl8.6 | base | 0 | 376 | 48 | 0 | 53 |
| tcl8.6 | fixed | 0 | 424 | 0 | 0 | 53 |
| tcl9.1 | base0 | 0 | 424 | 0 | 0 | 53 |
| tcl9.1 | base | 0 | 376 | 48 | 0 | 53 |
| tcl9.1 | fixed | 0 | 424 | 0 | 0 | 53 |

Classification changes (count over all dialect x fixture):

- base->fixed: FN-wrongname -> FN: 4
- base->fixed: FP -> TN: 192
- base0->base: FN -> FN-wrongname: 4
- base0->base: TN -> FP: 192

Same class but different W210 set: {}
