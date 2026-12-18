proc f {a} {
    puts [info vars ::ns::*]
}
proc g {} {
    puts [info vars ::ns::*]
}
g
