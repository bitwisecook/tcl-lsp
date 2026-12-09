proc p {opt} {
    if {$opt eq "m"} { set a(m) 1 }
    set k m
    puts [info exists a($k)]
}
