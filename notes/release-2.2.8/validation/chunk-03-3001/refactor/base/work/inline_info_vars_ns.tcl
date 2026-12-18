proc f {a} {
    puts [info vars ::ns::*]
}
proc g {} {
    f 1
}
g
