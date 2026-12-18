proc p {} {
puts [list [set a(k) 1] [unset a(k)] $a(k)]
}
p
