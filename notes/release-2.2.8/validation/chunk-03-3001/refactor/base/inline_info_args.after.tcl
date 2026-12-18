proc f {a} {
    puts [info args f]
}
proc g {} {
    puts [info args f]
}
g
