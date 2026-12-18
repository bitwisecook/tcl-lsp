proc g {} {
    set x 1
    set nm x; upvar 1 $nm y; puts [info exists y]
    puts $x
}
g
