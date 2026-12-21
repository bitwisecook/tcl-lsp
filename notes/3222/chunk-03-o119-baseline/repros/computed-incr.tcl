proc p {} {
    set n 9223372036854775807
    set d 1
    set cmd incr
    $cmd n $d
    return $n
}
puts "value=[p]"
