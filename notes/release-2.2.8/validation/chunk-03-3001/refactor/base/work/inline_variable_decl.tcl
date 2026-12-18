proc f {a} {
    variable vv; puts [info exists vv]
}
proc g {} {
    f 1
}
g
