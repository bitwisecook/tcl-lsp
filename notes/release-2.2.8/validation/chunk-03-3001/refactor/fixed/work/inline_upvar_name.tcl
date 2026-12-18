proc f {a} {
    set nm x; upvar 1 $nm y; puts [info exists y]
}
proc g {} {
    f 1
}
g
