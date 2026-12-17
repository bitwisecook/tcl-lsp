namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
proc Make {args} {global absent; dict set absent a 1}
Make new
puts [dict get $absent a]
