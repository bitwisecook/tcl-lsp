proc g {} {
    set x 1
    puts [expr {[info level] == 2}]
    puts $x
}
g
