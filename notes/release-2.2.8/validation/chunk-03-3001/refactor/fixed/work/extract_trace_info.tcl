proc g {} {
    set x 1
    puts [trace info variable x]
    puts $x
}
g
