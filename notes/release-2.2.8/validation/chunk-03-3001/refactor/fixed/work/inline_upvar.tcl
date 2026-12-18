proc f {a} {
    upvar 1 zz y; puts [info exists y]
}
proc g {} {
    f 1
}
g
