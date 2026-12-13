interp create child; set prefix ""; puts $prefix[interp delete child]; puts [interp eval child {set x 1}]
