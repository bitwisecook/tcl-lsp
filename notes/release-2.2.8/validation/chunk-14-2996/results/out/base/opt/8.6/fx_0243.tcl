# fixture 243: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_243 {} {set ::::n::v 3; if 1 "puts \$::::n::v"}
p_243
puts @@FXEND_243@@
