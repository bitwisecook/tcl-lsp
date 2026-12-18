proc g {} {
    set x 1
    if {[expr {[info level]}] > 0} {puts yes}
    puts $x
}
g
