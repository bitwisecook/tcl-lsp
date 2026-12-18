proc g {} {
    set x 1
    if {[info level] > 1} {puts deep}
    puts $x
}
g
