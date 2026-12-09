proc p {opt} {
    if {$opt eq "m"} { set a(m) 1 }
    puts [info exists a(m)]
}
