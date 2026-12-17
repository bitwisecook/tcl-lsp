proc p {} {
puts [list [array names a] [set a(k) 1]]
}
p
