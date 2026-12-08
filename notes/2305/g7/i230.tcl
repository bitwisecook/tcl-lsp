set go 1
if {[gets stdin] eq "q"} { set ::go 0 }
if {$go} {puts a} else {puts b}
