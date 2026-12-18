proc f {a} {
    puts [lindex {a b c} 1]
}
proc g {} {
    f 1
}
g
