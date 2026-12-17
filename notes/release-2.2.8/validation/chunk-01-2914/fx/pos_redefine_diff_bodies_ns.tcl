package require tcltest
namespace eval n {proc Make {args} {return a}; proc Make {args} {return b}}
proc run {} {n::Make; puts $absent}
run
