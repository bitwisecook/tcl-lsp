proc g {} {
    set x 1
    puts [subst {[info level]}]
    puts $x
}
g
