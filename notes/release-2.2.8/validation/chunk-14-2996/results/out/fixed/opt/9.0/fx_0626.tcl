# fixture 626: T-brace-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set {a b} 1
eval {puts ${a b}}
puts @@FXEND_626@@
