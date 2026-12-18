# fixture 624: T-brace-gl
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set {::g} 1
if 1 "puts \${::g}"
puts @@FXEND_624@@
