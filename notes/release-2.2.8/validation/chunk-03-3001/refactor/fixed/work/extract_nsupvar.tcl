proc g {} {
    set x 1
    namespace upvar ns n y; puts [info exists y]
    puts $x
}
g
