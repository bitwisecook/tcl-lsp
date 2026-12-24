proc p {} {
    for {set i 0} {$i < 4} {incr i} {return found}
    puts x
}
puts [p]
