proc f {a} {
    puts [string cat [info level]]
}
proc g {} {
    f 1
}
g
