proc g {} {
    set x 1
    puts [expr {[info frame] > 0}]
    puts $x
}
g
