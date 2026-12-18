proc f {a} {
    puts [file tail [info script]]
}
proc g {} {
    f 1
}
g
