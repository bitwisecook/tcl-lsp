proc p {} {
proc regexp {args} {return 0}
puts [list [regexp a a x] $x]
}
p
