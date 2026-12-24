proc p {} {
    set i 1
    foreach a($i) {5 6} {}
    if {[array exists a]} {puts yes} else {puts no}
}
p
