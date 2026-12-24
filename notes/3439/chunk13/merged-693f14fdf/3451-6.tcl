proc p {} {
    set i 1
    incr a(1)
    if {[array exists a]} {puts yes} else {puts no}
}
p
