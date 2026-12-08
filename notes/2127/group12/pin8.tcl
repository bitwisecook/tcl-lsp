set out {}
foreach n [list 100000000000 99999999999999999999 4294967295 -4294967295 18446744069414584321 9223372036854775808 0xffffffffffffffff 09 {a b} [string repeat 9x 30] [expr {1.5}] NaN Inf] {
    set ::errorCode NONE
    lappend out [list $n [catch {string repeat ab $n} r] $r $::errorCode]
}
puts [join $out \n]
