proc p {opt} {
    if {$opt eq "m"} { set x 1 }
    while {[info exists x]} { break }
}
