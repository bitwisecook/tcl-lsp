auto_load parray
rename unknown _unknown
proc unknown {args} {uplevel 1 {set x 99}; return}
proc p {} {set x 1; array set a {k v}; parray a; return $x}
puts [p]
