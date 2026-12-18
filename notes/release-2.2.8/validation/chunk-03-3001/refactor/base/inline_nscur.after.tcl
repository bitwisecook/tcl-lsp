proc f {a} {
    puts [namespace current]
}
proc g {} {
    puts [namespace current]
}
g
