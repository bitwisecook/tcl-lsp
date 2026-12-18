proc collect {items} {
    set out {}
    foreach it $items {
        if {$it > 2} {lappend out $it}
    }
    return [llength $out]
}
puts [collect {1 2 3 4}]
