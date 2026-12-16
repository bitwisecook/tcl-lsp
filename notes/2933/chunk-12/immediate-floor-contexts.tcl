proc step {} {
    set n -9223372036854775681
    puts [incr n -127]
    set n -9223372036854775681
    puts [incr n -128]
    set n -9223372036854775681
    set direct [incr n -128]
    puts $direct
    set n -9223372036854775681
    incr n -128
    puts $n
    set n -9223372036854775681
    set amount -128
    puts [incr n $amount]
    set n -9223372036854775681
    puts [eval {incr n -128}]
}
step
