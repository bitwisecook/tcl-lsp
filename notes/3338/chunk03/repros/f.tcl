proc p {flag x} {set long 1; if {$x} {puts $long}; return [expr $flag]}
puts [p {$long+1} 0]
