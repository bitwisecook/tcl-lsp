proc f {a} {
    puts [lsort [info locals]]
}
proc g {} {
    f 1
}
g
