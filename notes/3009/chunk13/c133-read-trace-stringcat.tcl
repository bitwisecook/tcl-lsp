proc read_q {args} {
    puts TRACE
    proc ::expr args {return hijack}
}
set ::q 0
trace add variable ::q read read_q
proc run {} {puts [string cat [set ::q] [expr {1+1}]]}
run
