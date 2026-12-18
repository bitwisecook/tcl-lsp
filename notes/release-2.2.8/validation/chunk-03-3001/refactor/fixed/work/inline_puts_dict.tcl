proc f {a} {
    puts [dict create a 1]
}
proc g {} {
    f 1
}
g
