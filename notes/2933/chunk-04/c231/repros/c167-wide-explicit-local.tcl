proc p {} {
    set n 9223372036854775807
    incr n 1
    return $n
}
puts [p]
