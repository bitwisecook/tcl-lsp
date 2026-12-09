proc p {opt} {
    if {$opt eq "m"} { set multi(m) 1 }
    if {[info exists multi($opt)]} { puts y }
}
