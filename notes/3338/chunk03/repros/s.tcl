proc p {s x} {set long 1; if {$x} {puts [subst $s]; puts $long}}
p {$long} 1
