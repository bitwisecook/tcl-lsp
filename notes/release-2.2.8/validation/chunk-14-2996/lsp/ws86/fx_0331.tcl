# tcl-dialect: tcl8.6
# fixture 331: P-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_331 {} {set 変数 3; if 1 "puts \$変数"}
p_331
puts @@FXEND_331@@
