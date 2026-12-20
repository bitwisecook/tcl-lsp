proc p {} {
    set a(k) 9223372036854775807
    incr a(k)
    return $a(k)
}
puts [p]
