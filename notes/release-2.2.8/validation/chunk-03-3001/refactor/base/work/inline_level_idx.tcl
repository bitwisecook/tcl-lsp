proc f {a} {
    puts [lindex {a b c} [info level]]
}
proc g {} {
    f 1
}
g
