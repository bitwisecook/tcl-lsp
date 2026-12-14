proc p {} {
    set n 9223372036854775807
    return [incr n]
}
puts [p]
