proc p {x} {set b 7; set c [expr {(1.50) ? ( 0x1F ) : (({})) ? $b : 1 - 3}]; append c z; return $c}
puts [p 1]
