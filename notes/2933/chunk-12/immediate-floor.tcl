proc step {} {
    set n -9223372036854775681
    puts [incr n -127]
    set n -9223372036854775681
    puts [incr n -128]
}
step
