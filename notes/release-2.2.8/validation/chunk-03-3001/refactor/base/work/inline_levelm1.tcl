proc f {a} {
    puts [info level -1]
}
proc g {} {
    f 1
}
g
