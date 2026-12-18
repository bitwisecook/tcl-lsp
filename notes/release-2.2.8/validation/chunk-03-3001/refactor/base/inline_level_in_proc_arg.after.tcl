proc f {a} {
    puts [list [info level] [info level 0]]
}
proc g {} {
    puts [list [info level] [info level 0]]
}
g
