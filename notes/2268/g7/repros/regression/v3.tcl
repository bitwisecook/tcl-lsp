proc p {opt} {
    if {$opt eq "m"} { set x 1 }
    info exists x
}
