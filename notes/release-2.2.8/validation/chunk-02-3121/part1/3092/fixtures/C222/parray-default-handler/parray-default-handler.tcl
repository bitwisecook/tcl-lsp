proc p {} {set x 1; array set a {k v}; parray a; return $x}
puts [p]
