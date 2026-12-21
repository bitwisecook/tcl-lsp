proc p {} {
    set a(n) -9223372036854775808
    set d -1
    puts "value=[incr a(n) $d]"
}
p
