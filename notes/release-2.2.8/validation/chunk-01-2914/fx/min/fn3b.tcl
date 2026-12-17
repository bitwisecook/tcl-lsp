package require tcltest
proc Make {args} {return obj}
Make new
namespace eval n {puts $absent}
