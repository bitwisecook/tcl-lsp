proc p {b} {
    scan $b %s hex
    puts [list $hex [incr n]]
}
p abcd
