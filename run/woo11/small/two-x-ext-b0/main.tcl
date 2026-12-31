oo::class create X {method f args {return xf}}
source [file join [file dirname [info script]] b.tcl]
oo::class create C {constructor {} {oo::objdefine [self] mixin X}
method k {} {}}
puts [[C new] nope 1]
