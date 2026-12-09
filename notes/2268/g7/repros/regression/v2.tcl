proc p {opt} {
    if {$opt eq "m"} { set x 1 }
    puts [info exists x]
}
