while {1} {
    puts $g
    foo
    if {$g == 1} break
    set g 1
}
