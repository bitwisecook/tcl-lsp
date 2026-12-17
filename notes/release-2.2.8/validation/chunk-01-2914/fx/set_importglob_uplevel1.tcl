namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
proc Make {args} {uplevel 1 {set absent 1}}
proc run {} {Make new; puts $absent}
run
