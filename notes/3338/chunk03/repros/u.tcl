proc p {s x} {set long 1; if [subst $s] {puts $long}}
p {$long} 0
