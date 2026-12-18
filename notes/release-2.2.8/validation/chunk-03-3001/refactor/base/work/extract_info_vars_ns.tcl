proc g {} {
    set x 1
    puts [info vars ::ns::*]
    puts $x
}
g
