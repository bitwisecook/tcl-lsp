rename incr plus
proc p {} {
    set n 9223372036854775807
    set d 1
    plus n $d
    return $n
}
puts "value=[p]"
