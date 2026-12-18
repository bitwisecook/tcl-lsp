proc f {a} {
    puts [format %d $a]
}
proc g {} {
    f 1
}
g
