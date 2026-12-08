proc p {} { set x [string range foobar 0 2]; return $x }
puts [p]
proc string {args} { return SHADOW }
puts [p]
