proc p {c} {
    if {$c} { set x 1 }
    if {[info exists x]} { puts $x }
}
p 1
p 0
