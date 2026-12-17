package require tcltest
namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
proc Make {args} {return obj}
proc run {} {Make new; puts $absent}
run
