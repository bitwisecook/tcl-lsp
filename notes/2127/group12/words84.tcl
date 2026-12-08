foreach n [list 09 0o7 0b11 1_0 "a b" [string repeat 9x 30] [expr {1.5}] [expr {2.0}] 1099511627776 [expr {-2147483647-1}] 0x80000000 -0x80000000 " 0x10 " Inf NaN 9223372036854775808 -9223372036854775809 0xffffffffffffffff] {
    set ::errorCode NONE
    set rc [catch {string repeat ab $n} r]
    puts [list $n $rc [string range $r 0 90] $::errorCode]
}
