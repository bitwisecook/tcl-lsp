proc g {} {
    set x 1
    puts [join [list [info level] 3]]
    puts $x
}
g
