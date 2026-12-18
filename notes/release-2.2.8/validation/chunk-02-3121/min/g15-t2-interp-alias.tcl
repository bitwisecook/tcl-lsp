proc regexDemo {s} {
    set start 0
    while {[regexp -indices -start $start -- {(a)} $s m g1]} {
        lassign $g1 a b
        set start [expr {$b + 1}]
    }
}
proc add {a b} {expr {$a+$b}}; interp alias {} mine {} ::add
