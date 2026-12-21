proc p {} {
    set n -9223372036854775808
    set d -1
    puts "value=[incr n $d]"
}
p
