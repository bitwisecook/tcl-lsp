proc g {} {
    set x 1
    eval puts \[info level\]
    puts $x
}
g
