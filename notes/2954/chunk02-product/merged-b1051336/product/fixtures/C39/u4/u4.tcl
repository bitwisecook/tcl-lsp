foo
while {1} {
    if {[llength $argv]} { set g 2 }
    puts $g
    if {$g == 1} break
    set g 1
}
