proc p {} {
    upvar 0 a(k) el
    puts [list [set el 1] $a(k)]
}
p
