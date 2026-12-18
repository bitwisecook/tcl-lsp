proc f {a} {
    puts [lindex {a b c} 1]
}
proc g {} {
    puts [lindex {a b c} 1]
}
g
