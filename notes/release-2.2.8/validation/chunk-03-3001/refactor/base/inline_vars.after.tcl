proc f {a} {
    puts [lsort [info vars]]
}
proc g {} {
    puts [lsort [info vars]]
}
g
