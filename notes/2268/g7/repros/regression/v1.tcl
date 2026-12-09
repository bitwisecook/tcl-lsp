proc p {opt} {
    if {$opt eq "m"} { set x 1 }
    if {[info exists x]} { puts y }
}
