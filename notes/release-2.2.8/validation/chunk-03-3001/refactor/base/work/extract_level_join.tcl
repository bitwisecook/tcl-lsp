proc g {} {
    set x 1
    puts [expr {[info} {level]}]
    puts $x
}
g
