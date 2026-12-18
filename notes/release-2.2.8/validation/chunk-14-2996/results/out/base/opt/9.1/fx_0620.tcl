# fixture 620: T-brace-na
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set {م} 1
if 1 "puts \${م}"
puts @@FXEND_620@@
