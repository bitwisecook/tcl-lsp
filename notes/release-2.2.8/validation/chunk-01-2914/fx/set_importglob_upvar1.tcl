namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
proc Make {args} {upvar 1 absent a; set a 1}
proc run {} {Make new; puts $absent}
run
