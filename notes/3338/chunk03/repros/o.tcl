proc p {flag x} {set long 1; if {$x} {while $flag {puts w; break}; puts $long}}
p {$long==1} 1
