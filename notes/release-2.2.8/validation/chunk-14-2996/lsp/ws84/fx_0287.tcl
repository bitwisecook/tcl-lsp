# tcl-dialect: tcl8.4
# fixture 287: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_287 {} {set متغير 3; if 1 "puts \$متغير"}
p_287
puts @@FXEND_287@@
