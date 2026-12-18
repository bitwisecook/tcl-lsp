# tcl-dialect: tcl8.6
# fixture 332: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_332 {} {set 変数 3; eval {puts $変数}}
p_332
puts @@FXEND_332@@
