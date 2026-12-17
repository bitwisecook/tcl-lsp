namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
set def {proc Make {args} {uplevel #0 {set absent 1}}}
eval $def
Make new
puts $absent
