interp hide {} concat
interp marktrusted {}
puts [list [info commands concat] [lsearch [interp hidden] concat]]
interp create c
interp hide c list
interp marktrusted c
puts [list [c eval {info commands list}] [lsearch [interp hidden c] list]]
interp create -safe s
set before [llength [interp hidden s]]
interp marktrusted s
puts [list [interp issafe s] [expr {[llength [interp hidden s]] == $before}] [s eval {info commands file}]]
