proc g {} {
    set x 1
    while {[info level] > 5} {}; puts done
    puts $x
}
g
