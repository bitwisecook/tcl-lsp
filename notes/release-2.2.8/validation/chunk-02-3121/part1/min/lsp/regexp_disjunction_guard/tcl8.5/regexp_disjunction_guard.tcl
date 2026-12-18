proc p {line bypass} {
    while {[regexp {(a)} $line -> start] || $bypass} {
        set start [lindex $start 0]
        break
    }
}
p b 1
