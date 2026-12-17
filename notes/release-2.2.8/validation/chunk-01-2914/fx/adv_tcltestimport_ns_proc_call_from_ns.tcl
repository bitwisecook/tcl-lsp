package require tcltest
namespace import ::tcltest::*
namespace eval n {proc Make {args} {return obj}; Make new; puts $absent}
