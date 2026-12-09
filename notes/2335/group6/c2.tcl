foo
unset -nocomplain g
while {1} {
    puts $g
    if {$g == 1} break
    set g 1
}
