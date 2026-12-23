proc p {flag x} {set long 1; if {$x} {puts $long}; if $flag {puts b}}
p {$long==1} 0
