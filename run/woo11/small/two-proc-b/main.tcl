oo::class create X {method f args {return xf}}
oo::class create C {constructor {} {oo::objdefine [self] mixin X}
method k {} {}}
source [file join [file dirname [info script]] b.tcl]
ext
puts [[C new] nope 1]
