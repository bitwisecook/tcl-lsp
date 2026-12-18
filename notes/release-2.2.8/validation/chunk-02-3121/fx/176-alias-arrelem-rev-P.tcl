proc p {} {
upvar 0 a(k) el
puts [list [set a(k) 1] $el]
}
p
