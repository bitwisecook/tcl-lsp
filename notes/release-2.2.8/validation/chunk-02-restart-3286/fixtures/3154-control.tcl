proc p {str re} {
    set start 0
    while {[regexp -start $start -indices -- $re $str match submatch]} {
        puts $subStart
        foreach {subStart subEnd} $submatch break
        set start [expr {[lindex $match 1] + 1}]
    }
}
p "a-b" {(-)}
