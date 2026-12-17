namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
proc Make {n} {upvar 1 $n v; set v 1}
proc run {} {Make absent; puts $absent}
run
