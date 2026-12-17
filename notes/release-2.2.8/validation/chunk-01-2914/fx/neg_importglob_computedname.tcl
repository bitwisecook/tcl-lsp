namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
proc Make {args} {uplevel 1 {set absent 1}}
proc run {} {set cmd Make; $cmd new; puts $absent}
run
