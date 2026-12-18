proc f {a} {
    puts [namespace current]
}
proc g {} {
    f 1
}
g
