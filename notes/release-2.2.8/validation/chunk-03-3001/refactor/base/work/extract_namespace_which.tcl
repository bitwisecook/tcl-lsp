proc g {} {
    set x 1
    puts [namespace which -command f]
    puts $x
}
g
