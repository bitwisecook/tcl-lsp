# 8.4 and 8.5 inline `incr` for amounts from -127 to 127, and their inline
# arithmetic wraps where the command promotes (#2933).
proc step {} {
    foreach start {-9223372036854775681 9223372036854775680 5} {
        set n $start
        set direct [incr n -127]
        set n $start
        set beyond [incr n -128]
        set n $start
        incr n 127
        set above $n
        set n $start
        incr n 128
        set amount -128
        set m $start
        puts [list $start $direct $beyond $above $n [incr m $amount]]
    }
}
step
