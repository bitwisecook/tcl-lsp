# Uncaught errors are reported; print errorCode via bgerror-free path then exit.
proc p {name} {set a(k) 1; return [incr $name]}
if {[catch {p a} msg]} {puts stderr "E: $msg | $::errorCode"; exit 3}
