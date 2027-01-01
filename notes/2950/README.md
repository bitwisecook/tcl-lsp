# Trial for #2950 and measurements for #2969

Not for merging: no tests, Clippy or corpus comparison have been run on it.
Base: `rust` 8a8cec7400.

Analysis only, nested `[catch {...}]` (`nest.py N`, example `zz_nest`, opt level 1):

| Depth | One build per script | Also shared texts and walks |
| --- | --- | --- |
| 20 | 0.66 s | 0.48 s |
| 40 | 3.5 s | 2.4 s |
| 75 | 19.3 s | 12.6 s |
| 150 | not measured | 132 s |

Time grows with the cube of the depth. Each level is built with all the levels
below it, and for each of its commands `command_reaches_unseen`,
`EagerInvocations::walked` and `called_bodies::Frame` walk those levels again.

#2969, the two duplicate unit builds as a share of all instructions of
`tcl minify --aggressive`, eight files by size: 165 B 1.3%, 715 B 1.1%,
1.8 KB 2.9%, 3.2 KB 4.0%, 5.0 KB 2.6%, 8.6 KB 15.5%, 15.6 KB 8.7%, 43 KB 14.2%;
9.9% of the eight together.

`grow.py` compares call counts of two callgrind files, `units.py` gives the cost
of the unit builds in one.
