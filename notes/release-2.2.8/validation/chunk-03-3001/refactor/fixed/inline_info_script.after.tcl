proc f {a} {
    puts [file tail [info script]]
}
proc g {} {
    puts [file tail [info script]]
}
g
