set ys [list]
foreach i {1 2 3 4 5} {
    if {$i > 3} break
    if {$i % 2} {
        dict lappend ys k $i
    }
}
puts [dict size $ys]
