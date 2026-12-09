proc p {} {
    foreach x {} {}
    if {[info exists x]} { puts yes }
    puts $x
}
p
