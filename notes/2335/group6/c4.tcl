proc p {} {
    foo
    while {1} {
        puts $g
        if {$g == 1} break
        set g 1
    }
}
p
