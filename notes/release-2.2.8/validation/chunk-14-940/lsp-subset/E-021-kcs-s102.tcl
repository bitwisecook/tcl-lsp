set total 0
foreach item {1 2 3} {
    set total [expr {$total + 1}]
    set total [string range $total 0 end]
}
puts $total
