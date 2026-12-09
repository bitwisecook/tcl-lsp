proc p {c} {
    if {$c} { set x 1 }
    if {[llength [info vars x]]} { puts $x }
}
p 1
p 0
