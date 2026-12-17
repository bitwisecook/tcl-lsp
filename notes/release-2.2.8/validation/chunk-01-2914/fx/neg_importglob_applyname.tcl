namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
apply {{n} {proc $n {args} {uplevel 1 {set absent 1}}}} Make
proc run {} {Make new; puts $absent}
run
