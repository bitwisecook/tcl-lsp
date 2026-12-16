proc expr_trace {args} {
    puts TRACE
    proc ::expr args {return hijack}
}
set ::value 2
trace add variable ::value read expr_trace
proc first {} {puts [expr $::value+1]; puts [expr $::value+1]}
first
puts [expr {5+1}]
