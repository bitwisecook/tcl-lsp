proc p {} {
    set i 1
    incr a($i)
    if {[array exists a]} {puts yes} else {puts no}
}
p
