proc g {} {
    set x 1
    puts [lindex [list $a b] 0]
    puts $x
}
g
