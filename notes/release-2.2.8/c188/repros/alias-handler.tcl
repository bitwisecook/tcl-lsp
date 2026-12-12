rename unknown _unknown
proc missing {args} {uplevel 1 {set x 99}; return}
interp alias {} unknown {} missing
proc p {} {set x 1; array set a {k v}; parray a; return $x}
puts [p]
