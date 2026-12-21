proc p {} {
    set n 9223372036854775807
    set d -1
    puts "value=[incr n $d]"
}
p
