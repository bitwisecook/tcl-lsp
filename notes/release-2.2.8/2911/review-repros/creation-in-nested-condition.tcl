puts [if {[interp create child] ne ""} {interp eval child {set x 1}}]
