proc f {a} {
    puts [lindex [list $a b] 0]
}
proc g {} {
    puts [lindex [list 1 b] 0]
}
g
