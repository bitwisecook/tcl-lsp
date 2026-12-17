proc p {} {
upvar 0 arr al
puts [list [array set al {k 1}] $arr(k)]
}
p
