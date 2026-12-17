namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
rename proc ::saved
interp alias {} [string trim { proc }] {} ::saved
proc Make {args} {uplevel 1 {set absent 1}}
proc run {} {Make new; puts $absent}
run
