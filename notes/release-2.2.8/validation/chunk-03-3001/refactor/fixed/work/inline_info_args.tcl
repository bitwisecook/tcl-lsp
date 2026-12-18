proc f {a} {
    puts [info args f]
}
proc g {} {
    f 1
}
g
