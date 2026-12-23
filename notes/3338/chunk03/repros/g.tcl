proc p {flag x} {set long 1; if {$x} {puts [expr $flag]; puts $long}}
p {$long+1} 1
