set items [list 1 2 3]
foreach item $items {
    puts [expr {$item + 0}]
    puts [lindex $item 0]
}
