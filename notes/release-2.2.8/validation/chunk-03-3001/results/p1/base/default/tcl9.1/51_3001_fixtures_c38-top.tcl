puts "FXMARK 51_3001_fixtures_c38-top"
set go 1
if {[gets stdin] eq "q"} { set ::go 0 }
if {$go} {puts a} else {puts b}
