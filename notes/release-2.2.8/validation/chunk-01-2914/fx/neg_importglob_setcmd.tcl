namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
proc Make {args} {uplevel 1 {set absent 1}}
set cmd Make
proc run {} {global cmd; [set cmd] new; puts $absent}
run
