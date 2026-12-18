proc f {a} {
    puts [format %d [info level]]
}
proc g {} {
    f 1
}
g
