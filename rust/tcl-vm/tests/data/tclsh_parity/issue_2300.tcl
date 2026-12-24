# #2300: runtime/rust: `namespace forget` of a command imported from the global namespace removes nothing
proc g {} {}
namespace eval :: {namespace export g}
namespace eval n {namespace import ::g}
namespace eval n {namespace forget ::g}
puts [info commands n::g]
