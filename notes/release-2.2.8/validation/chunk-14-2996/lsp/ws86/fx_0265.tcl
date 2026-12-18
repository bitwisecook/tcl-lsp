# tcl-dialect: tcl8.6
# fixture 265: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_265 {} {set م 3; if 1 "puts \$م"}
p_265
puts @@FXEND_265@@
