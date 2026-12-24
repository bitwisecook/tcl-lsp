proc p {} {
    set d 1
    set cmd incr
    set n 9223372036854775807
    $cmd n $d
    return $n
}
puts [p]
