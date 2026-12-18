proc g {} {
    set x 1
    puts [catch {info level 5} r]
    puts $x
}
g
