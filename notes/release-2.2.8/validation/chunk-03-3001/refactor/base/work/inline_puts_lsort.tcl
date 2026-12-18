proc f {a} {
    puts [lsort {c b a}]
}
proc g {} {
    f 1
}
g
