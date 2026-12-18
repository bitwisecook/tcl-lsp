proc f {a} {
    puts [info level -1]
}
proc g {} {
    puts [info level -1]
}
g
