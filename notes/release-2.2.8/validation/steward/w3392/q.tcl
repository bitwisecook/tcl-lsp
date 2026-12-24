set log {}
proc p {} {global d; try {dict update d k k {set k 2; return -code error q; set k 3}} finally {lappend ::log f}}
set d {k 1 o 2}
puts [catch p m]:$m:$d:$log
