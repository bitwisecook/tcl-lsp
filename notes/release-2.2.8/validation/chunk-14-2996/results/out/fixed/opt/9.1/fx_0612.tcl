# fixture 612: T-brace-col
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set {a:b} 1
if 1 "puts \${a:b}"
puts @@FXEND_612@@
