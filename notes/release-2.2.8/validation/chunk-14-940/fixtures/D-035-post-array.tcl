set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
array set arr [list n [llength $ys]]
puts $arr(n)
