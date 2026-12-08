proc foo {} {}
set ::g 5
foo
if {$g} {puts yes}
