proc f {a} {
    puts [list a b c]
}
proc g {} {
    f 1
}
g
