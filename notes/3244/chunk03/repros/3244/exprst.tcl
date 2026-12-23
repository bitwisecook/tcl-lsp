proc p {x} {
    set n 41
    puts a
    if {$x} {set y [expr {[set n]+$n}]; puts $y}
}
p 1
p 0
