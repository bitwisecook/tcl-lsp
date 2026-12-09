proc p {opt} {
    if {$opt eq "m"} { set multi(m) 1 }
    while {[info exists multi(m)]} { break }
}
