proc f {a} {
    puts [format %d 7]
}
proc g {} {
    f 1
}
g
