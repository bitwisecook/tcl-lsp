proc p {a} {if {$a} {return 1}; return 2}
set ::v 0
trace add variable ::v write {apply {args {puts [catch {p maybe} m]; puts $m}}}
set ::v 1
puts [p 0]
