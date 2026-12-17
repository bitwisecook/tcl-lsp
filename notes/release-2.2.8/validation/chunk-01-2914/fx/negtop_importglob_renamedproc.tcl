namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
rename proc ::saved
interp alias {} [string trim { proc }] {} ::saved
proc Make {args} {uplevel #0 {set absent 1}}
Make new
puts $absent
