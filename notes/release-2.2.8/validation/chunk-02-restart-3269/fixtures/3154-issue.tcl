proc p {str re} {
    set start 0
    while {[regexp -start $start -indices -- $re $str match submatch]} {
        foreach {subStart subEnd} $submatch break
        puts [list $subStart $subEnd]
        set start [expr {[lindex $match 1] + 1}]
    }
}
p "a-b" {(-)}
