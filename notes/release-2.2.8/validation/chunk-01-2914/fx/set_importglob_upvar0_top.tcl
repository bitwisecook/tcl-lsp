namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
proc Make {args} {upvar #0 absent a; set a 1}
Make new
puts $absent
