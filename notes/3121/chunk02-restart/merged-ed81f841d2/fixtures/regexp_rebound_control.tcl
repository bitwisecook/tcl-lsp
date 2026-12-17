proc noout args {return 1}
set target noout
interp alias {} regexp {} $target
proc p {line} {
    while {[regexp {(a)} $line -> start]} {
        set start [lindex $start 0]
        break
    }
}
p abc
