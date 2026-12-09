proc p {} {
    foreach x {} {}
    puts [info exists x]
}
p
