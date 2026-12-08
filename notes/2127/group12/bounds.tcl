foreach n {2147483647 2147483648 3000000000 4294967295 4294967296 -2147483648 -2147483649 -4294967295 -4294967296 0x7fffffff 0xffffffff 1e3 " 5 " 0o7 07 1_0} {
    set rc [catch {string length [string repeat a $n]} r]
    puts [list $n $rc [string range $r 0 90] [lrange $::errorCode 0 1]]
}
foreach n {1073741824 1073741823 1500000000} {
    set rc [catch {string length [string repeat ab $n]} r]
    puts [list ab*$n $rc [string range $r 0 90] [lrange $::errorCode 0 1]]
}
