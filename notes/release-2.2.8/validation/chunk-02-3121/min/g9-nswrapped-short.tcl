namespace eval ::text {
    proc regexDemo {s} {
        set start 0
        while {[regexp -indices -start $start -- {(a)} $s m g1]} {
            lassign $g1 a b
            set start [expr {$b + 1}]
        }
    }
}
