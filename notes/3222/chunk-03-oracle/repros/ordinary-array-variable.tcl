proc p {} {
    set a(n) 40
    set d 2
    puts "value=[incr a(n) $d]"
}
p
