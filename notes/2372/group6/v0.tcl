proc p {c} {
    if {$c} { set x 1 }
    if {[info vars x] ne ""} { puts $x }
}
p 1
p 0
