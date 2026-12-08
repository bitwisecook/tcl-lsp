proc p {} {
    set a(k) 1
    if {[info exists a(j)]} { puts $a(j) }
}
p
