proc f {a} {
    puts [list $a $a]
}
proc g {} {
    f 1
}
g
