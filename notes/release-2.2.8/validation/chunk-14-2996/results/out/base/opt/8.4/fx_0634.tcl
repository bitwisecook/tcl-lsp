# fixture 634: T-brace-tab
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set {a	b} 1
if 1 "puts \${a	b}"
puts @@FXEND_634@@
