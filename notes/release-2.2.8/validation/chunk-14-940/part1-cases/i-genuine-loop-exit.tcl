set x 1
foreach i {1 2} {
    if {[gets stdin] ne {}} {
        set x [list a b]
    }
}
puts [llength $x]
