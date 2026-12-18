proc f {a} {
    puts [info frame]
}
proc g {} {
    f 1
}
g
