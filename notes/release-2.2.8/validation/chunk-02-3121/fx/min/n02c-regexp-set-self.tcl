proc p {line} {
    while {[regexp {(a)} $line -> start]} {
        set start [lindex $start 0]
        break
    }
}
p abc
