proc p {} {
upvar 0 t a
trace add variable t write {apply {args {}}}
puts [list [set a 7] $t]
}
p
