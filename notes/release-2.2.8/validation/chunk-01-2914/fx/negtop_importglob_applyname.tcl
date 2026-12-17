namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
apply {{n} {proc $n {args} {uplevel #0 {set absent 1}}}} Make
Make new
puts $absent
