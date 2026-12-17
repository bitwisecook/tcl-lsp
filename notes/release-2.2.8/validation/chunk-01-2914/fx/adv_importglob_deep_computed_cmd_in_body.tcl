namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
set ::c uplevel
proc Make {args} {$::c #0 {set absent 1}}
Make new
puts $absent
