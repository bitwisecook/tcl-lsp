proc p {} {
    set n 9223372036854775807
    set prefix in
    "${prefix}cr" n 1
    puts $n
}
p
