set ys {}
for {set k 0} {$k < 3} {incr k} {
    if {$k % 2} {lappend ys $k}
    set ys [string trim $ys]
}
puts $ys
