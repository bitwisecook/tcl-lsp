proc p {} {
    set n 9223372036854775807
    incr n
    return $n
}
puts [p]
