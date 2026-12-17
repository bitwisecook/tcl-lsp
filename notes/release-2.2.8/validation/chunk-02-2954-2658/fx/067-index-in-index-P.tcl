proc p {} {
puts [list [set a(1) z] $a([set i 1])]
}
p
