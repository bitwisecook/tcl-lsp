namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
namespace eval n {variable absent; proc Make {} {variable absent; set absent 1}}
n::Make
namespace eval n {puts $absent}
