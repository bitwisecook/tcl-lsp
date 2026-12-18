proc p {} {
puts [list [array get a] [set a(k) 1]]
}
p
