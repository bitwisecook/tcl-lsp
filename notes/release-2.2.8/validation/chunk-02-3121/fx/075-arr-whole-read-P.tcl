proc p {} {
puts [list [set a(k) 1] [array get a]]
}
p
