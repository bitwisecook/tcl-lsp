puts "FXMARK 50_3001_fixtures_c38-proc"
set go 1
proc q {} {set ::go 0}
if {[gets stdin] eq "q"} { q }
if {$go} {puts a} else {puts b}
