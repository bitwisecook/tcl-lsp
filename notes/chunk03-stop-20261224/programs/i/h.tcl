proc p {flag x} {set long 1; if {[expr $flag]} {puts $long}}
p {$long==1} 1
