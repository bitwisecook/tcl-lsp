foreach text {1e-310 -1e-310 1e-306} {
    set x $text
    set ::errorCode NONE
    set code [catch {expr {$x*1}} result]
    puts [list $text $code $result $::errorCode]
}
