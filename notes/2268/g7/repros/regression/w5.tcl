proc p {opt} {
    if {$opt eq "m"} { set multi(m) 1 }
    puts [info exists multi($opt)]
}
