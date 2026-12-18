proc g {} {
    set x 1
    upvar 1 zz y; puts [info exists y]
    puts $x
}
g
