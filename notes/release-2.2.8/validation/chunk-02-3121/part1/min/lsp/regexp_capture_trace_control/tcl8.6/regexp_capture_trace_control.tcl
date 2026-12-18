proc vanish {name index op} {
    upvar 1 $name cell
    unset cell
}
proc p {line} {
    trace add variable start write vanish
    while {[regexp {(a)} $line -> start]} {
        set start [lindex $start 0]
        break
    }
}
p abc
