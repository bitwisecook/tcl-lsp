proc g {} {
    set x 1
    set a [expr {[info level] * 2}]; puts $a
    puts $x
}
g
