proc p {flag x} {set long 1; if {$x == 1} {puts x} elseif $flag {puts $long}}
p {$long==1} 2
