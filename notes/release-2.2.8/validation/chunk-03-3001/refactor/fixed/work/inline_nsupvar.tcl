proc f {a} {
    namespace upvar ns n y; puts [info exists y]
}
proc g {} {
    f 1
}
g
