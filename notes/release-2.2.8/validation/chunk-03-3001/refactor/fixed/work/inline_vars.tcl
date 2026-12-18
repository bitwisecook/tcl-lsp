proc f {a} {
    puts [lsort [info vars]]
}
proc g {} {
    f 1
}
g
