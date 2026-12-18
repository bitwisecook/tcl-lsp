proc f {a} {
    puts [lindex [list $a b] 0]
}
proc g {} {
    f 1
}
g
