proc p {flag x} {set long 1; if {$x} {puts $long}; for {set i 0} $flag {incr i} {puts w; break}}
p {$long==1} 0
