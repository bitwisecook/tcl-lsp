namespace eval ::text {
    proc regexDemo {s} {
        set re {(?i)\b([a-z]+)\b}
        set words {}
        set start 0
        while {[regexp -indices -start $start -- $re $s m g1]} {
            lassign $g1 a b
            lappend words [string range $s $a $b]
            set start [expr {$b + 1}]
        }
        set normalized [string tolower [join $words "-"]]
        set out [regsub -all {[^a-z\-]} $normalized {}]
        return $out
    }
}
