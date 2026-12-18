puts "FXMARK 26_2305__w210"
proc foo {} {}
set ::g 5
foo
if {$g} {puts yes}
