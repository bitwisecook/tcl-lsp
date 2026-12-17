proc p {} {
upvar 0 arr al
puts [list [set al(k) 1] $arr(k)]
}
p
