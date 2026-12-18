proc g {items} {
    set acc {}
    foreach x $items {
        if {$x > 1} {lappend acc $x}
        set acc "$acc,"
    }
    return $acc
}
puts [g {1 2 3}]
