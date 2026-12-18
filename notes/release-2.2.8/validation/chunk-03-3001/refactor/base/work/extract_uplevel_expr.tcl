proc g {} {
    set x 1
    puts [expr {[uplevel 1 {info level}]}]
    puts $x
}
g
