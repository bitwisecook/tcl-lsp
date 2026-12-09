proc p {c} {
    if {$c} { set x 1 }
    if {![catch {set _ $x}]} { puts $x }
}
p 1
p 0
