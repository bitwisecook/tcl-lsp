foreach n [list 09 0o7 0b11 1_0 0d5 "a b" [string repeat 9x 30] [expr {1.5}] [expr {2.0}] [expr {2**40}] [expr {-(2**31)}] 0x80000000 -0x80000000 " 0x10 " Inf NaN] {
    set ::errorCode NONE
    set rc [catch {string repeat ab $n} r]
    puts [list $n $rc [string range $r 0 90] $::errorCode]
}
