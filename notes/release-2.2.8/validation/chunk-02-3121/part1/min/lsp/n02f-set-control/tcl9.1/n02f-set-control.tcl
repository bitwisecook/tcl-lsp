proc p {b} {
    set hex $b
    puts [list $hex [incr n]]
}
p abcd
