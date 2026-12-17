package require tcltest
namespace import ::tcltest::*
proc Make {args} {return obj}
namespace eval n {Make new; puts $absent}
