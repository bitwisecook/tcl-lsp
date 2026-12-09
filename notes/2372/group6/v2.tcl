proc p {c} {
    if {$c} { set x 1 }
    if {[lsearch [info vars] x] > -1} { puts $x }
}
p 1
p 0
