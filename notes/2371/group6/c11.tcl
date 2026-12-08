proc p {} {
    set a(k) 1
    if {[info exists a(k)]} {
        unset a
        puts $a(k)
    }
}
p
