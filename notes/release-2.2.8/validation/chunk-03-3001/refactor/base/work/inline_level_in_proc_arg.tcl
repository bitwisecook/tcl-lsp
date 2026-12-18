proc f {a} {
    puts [list [info level] [info level 0]]
}
proc g {} {
    f 1
}
g
