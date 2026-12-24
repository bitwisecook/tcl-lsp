proc p {} {
    set i 1
    set z [lmap a($i) {1 2} {set i}]
    if {[array exists a]} {puts yes} else {puts no}
}
p
