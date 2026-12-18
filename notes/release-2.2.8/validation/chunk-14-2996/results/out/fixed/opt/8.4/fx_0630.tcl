# fixture 630: T-brace-arrelem2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set {a b}(c) 1
eval {puts ${a b}(c)}
puts @@FXEND_630@@
