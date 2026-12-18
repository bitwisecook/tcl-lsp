proc f {a} {
    puts [lsort [info locals]]
}
proc g {} {
    puts [lsort [info locals]]
}
g
