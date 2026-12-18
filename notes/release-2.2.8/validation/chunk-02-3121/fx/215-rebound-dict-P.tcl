proc p {} {
proc dict {args} {return 0}
puts [list [dict set x k v] $x]
}
p
