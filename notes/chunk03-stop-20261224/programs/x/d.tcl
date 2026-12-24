proc p {} {
    set z a
    set cmd incr
    set n 1
    $cmd n 2147483647
    return $n
}
puts [p]
