proc run {} {
    set y [list [proc ::expr args {return hijack}] [expr {1+1}]]
    puts $y
}
run
