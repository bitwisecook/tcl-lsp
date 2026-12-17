proc p {} {
proc lappend {args} {return 0}
puts [list [lappend x a] $x]
}
p
