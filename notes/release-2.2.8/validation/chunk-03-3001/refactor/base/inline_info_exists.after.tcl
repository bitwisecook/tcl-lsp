proc f {a} {
    puts [info exists x]
}
proc g {} {
    puts [info exists x]
}
g
