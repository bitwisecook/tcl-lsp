proc f {a} {
    puts [string map [list x [info level]] x]
}
proc g {} {
    puts [string map [list x [info level]] x]
}
g
