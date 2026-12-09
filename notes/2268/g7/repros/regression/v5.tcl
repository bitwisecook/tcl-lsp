proc p {opt} {
    if {$opt eq "m"} { set a(m) 1 }
    puts [array exists a]
}
