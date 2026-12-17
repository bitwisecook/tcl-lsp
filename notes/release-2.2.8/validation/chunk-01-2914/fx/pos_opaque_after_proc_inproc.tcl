proc Make {args} {return obj}
package require tcltest
proc run {} {Make new; puts $absent}
run
