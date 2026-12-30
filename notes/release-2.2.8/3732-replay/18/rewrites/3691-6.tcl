proc p {x} {set b 7; set c [expr {$x ? (1e3) : ("#") - $b - (1.50) ^ ("1.0") ? (-0.0) : ( 7 ) ? (("\$y")) : $x > $b}]; append c z; return $c}
puts [p 1]
