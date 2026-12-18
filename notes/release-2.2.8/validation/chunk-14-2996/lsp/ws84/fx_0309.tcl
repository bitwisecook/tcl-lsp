# tcl-dialect: tcl8.4
# fixture 309: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_309 {} {set café 3; if 1 "puts \$café"}
p_309
puts @@FXEND_309@@
