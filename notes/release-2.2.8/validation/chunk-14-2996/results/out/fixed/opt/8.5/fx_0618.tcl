# fixture 618: T-brace-arr
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set {a(x)} 1
if 1 "puts \${a(x)}"
puts @@FXEND_618@@
