namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
namespace eval n {proc Make {args} {return obj}; Make new; puts $absent}
