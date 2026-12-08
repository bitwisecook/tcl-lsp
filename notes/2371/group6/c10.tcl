set g 1
proc p {} {
    global g
    if {[info exists g]} {
        unset g
        puts $g
    }
}
p
