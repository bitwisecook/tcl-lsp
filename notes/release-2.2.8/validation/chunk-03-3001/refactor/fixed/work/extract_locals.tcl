proc g {} {
    set x 1
    puts [lsort [info locals]]
    puts $x
}
g
