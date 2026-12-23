proc p {} {
    set n 1
    return $n[set n 5]
}
puts [catch p r]$r
