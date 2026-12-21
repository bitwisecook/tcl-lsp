proc p {} {
    set a(n) 9223372036854775807
    set d -1
    puts "value=[incr a(n) $d]"
}
p
