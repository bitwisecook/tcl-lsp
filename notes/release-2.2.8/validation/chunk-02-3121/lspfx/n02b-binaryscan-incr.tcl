proc p {b} {
    binary scan $b H32 hex
    puts [list $hex [incr n]]
}
p 0123456789abcdef0123456789abcdef
