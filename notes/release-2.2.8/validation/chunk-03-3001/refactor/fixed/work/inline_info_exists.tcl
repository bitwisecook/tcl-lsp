proc f {a} {
    puts [info exists x]
}
proc g {} {
    f 1
}
g
