proc p {} {
trace add variable x write {apply {args {}}}
puts [list [set x 7] $x]
}
p
