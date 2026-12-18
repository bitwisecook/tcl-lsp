# fixture 628: T-brace-arrelem
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set {a b}(c) 1
if 1 "puts \${a b}(c)"
puts @@FXEND_628@@
