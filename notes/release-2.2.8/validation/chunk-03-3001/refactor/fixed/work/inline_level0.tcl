proc f {a} {
    puts [info level 0]
}
proc g {} {
    f 1
}
g
