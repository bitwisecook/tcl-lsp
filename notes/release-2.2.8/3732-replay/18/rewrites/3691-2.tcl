proc p {x} {set b 7; set c [expr {$x ? 0x1F ? ("010") : $b > 1 : (1.0)}]; append c z; return $c}
puts [p 1]
