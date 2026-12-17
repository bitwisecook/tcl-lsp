namespace eval ::src {proc decoy {} {}; namespace export decoy}
namespace import ::src::*
proc Impl {args} {global absent; set absent 1}
interp alias {} Make {} ::Impl
Make new
puts $absent
