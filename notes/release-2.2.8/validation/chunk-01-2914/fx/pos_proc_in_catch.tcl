package require tcltest
catch {proc Make {args} {return obj}}
proc run {} {Make new; puts $absent}
run
