proc p {flag x} {set long 1; if {$x} {puts $long}; while $flag {puts w; break}}
p {$long==1} 0
