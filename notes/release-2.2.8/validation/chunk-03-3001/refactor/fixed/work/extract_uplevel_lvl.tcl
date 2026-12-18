proc g {} {
    set x 1
    puts [uplevel 1 {info level}]
    puts $x
}
g
