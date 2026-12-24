proc p {} {
    set i 1
    set a($i) 1
    if {[array exists a]} {puts yes} else {puts no}
}
p
