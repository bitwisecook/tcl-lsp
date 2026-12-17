namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
set ::code {set ::absent 1}
proc Make {args} {eval $::code}
Make new
puts $absent
