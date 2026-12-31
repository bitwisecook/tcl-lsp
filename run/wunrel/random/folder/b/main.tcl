source [file join [file dirname [info script]] lib.tcl]
puts [llength [info object call [Alpha new] sum]]
proc cb {o args} {$o pong}
cb [Alpha new] 1
oo::define Alpha {unexport pong; export pong}
[Alpha new] pong
set cl Alpha
[$cl new] sum
