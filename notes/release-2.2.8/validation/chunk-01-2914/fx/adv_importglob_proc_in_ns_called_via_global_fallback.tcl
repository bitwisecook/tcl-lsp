namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
proc Make {args} {return obj}
namespace eval n {Make new; puts $absent}
