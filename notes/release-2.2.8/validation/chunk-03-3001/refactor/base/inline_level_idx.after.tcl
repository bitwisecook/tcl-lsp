proc f {a} {
    puts [lindex {a b c} [info level]]
}
proc g {} {
    puts [lindex {a b c} [info level]]
}
g
