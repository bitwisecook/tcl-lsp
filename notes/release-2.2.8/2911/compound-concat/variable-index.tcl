set prefix(child) ""; puts $prefix([interp create child]); puts [interp eval child {set x 1}]
