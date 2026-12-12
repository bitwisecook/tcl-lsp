rename unknown _unknown
proc unknown {args} {uplevel 1 {set x 99}; return}
proc p {} {set x 1; auto_qualify widget ::; return $x}
puts [p]
