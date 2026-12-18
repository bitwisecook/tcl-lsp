proc f {a} {
    puts [string map [list x [info level]] x]
}
proc g {} {
    f 1
}
g
