proc g {} {
    set x 1
    uplevel 1 {puts hi}
    puts $x
}
g
