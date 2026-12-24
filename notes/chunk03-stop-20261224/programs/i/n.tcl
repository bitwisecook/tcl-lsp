proc p {flag x} {set long 1; if {$x} {set y [expr $flag]; puts $long$y}}
p {$long==1} 1
