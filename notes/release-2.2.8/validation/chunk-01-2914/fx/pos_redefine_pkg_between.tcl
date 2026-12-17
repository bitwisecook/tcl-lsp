proc Make {args} {return a}
package require tcltest
proc Make {args} {return b}
proc run {} {Make new; puts $absent}
run
