namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
namespace eval n {proc Make {args} {return obj}}
set q [n::Make new]
puts $absent
