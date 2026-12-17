namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
proc Make {args} {global absent; set absent 1}
Make new
puts $absent
