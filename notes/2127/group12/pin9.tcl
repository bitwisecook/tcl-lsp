set out {}
foreach n {9223372036854775807 99999999999999999999 -4294967295 09 NaN} {
    set ::errorCode NONE
    lappend out [list $n [catch {string repeat ab $n} r] $r $::errorCode]
}
puts [join $out \n]
