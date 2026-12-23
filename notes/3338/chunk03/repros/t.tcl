proc p {s x} {set long 1; if {$x} {puts $long}; puts [subst $s]}
p {$long} 0
