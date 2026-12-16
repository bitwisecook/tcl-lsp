proc k {} {return [expr {1/0}]}
proc d {n} {return [expr {$n/0}]}
foreach call {k {d 1}} {
    set status [catch $call result]
    puts [list $call $status $result $::errorCode]
    puts $::errorInfo
}
