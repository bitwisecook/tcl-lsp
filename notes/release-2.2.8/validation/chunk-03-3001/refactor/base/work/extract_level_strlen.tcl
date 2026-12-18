proc g {} {
    set x 1
    puts [expr {[string length [info level]]}]
    puts $x
}
g
