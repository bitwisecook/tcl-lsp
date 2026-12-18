proc f {a} {
    puts [lsort {c b a}]
}
proc g {} {
    puts [lsort {c b a}]
}
g
