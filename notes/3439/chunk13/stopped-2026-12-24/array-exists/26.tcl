proc p {} {
    set i 1
    append a($i) x
    if {[array exists a]} {puts yes} else {puts no}
}
p
