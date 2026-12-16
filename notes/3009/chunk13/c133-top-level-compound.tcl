proc read_q {args} {
    puts TRACE
    proc ::expr args {return hijack}
}
set ::q 0
trace add variable ::q read read_q
puts [format %s%s [set ::q] x[expr {1+1}]]
