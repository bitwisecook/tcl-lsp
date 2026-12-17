namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
proc Make {args} {uplevel #0 {set absent 1}}
set cmd Make
$cmd new
puts $absent
