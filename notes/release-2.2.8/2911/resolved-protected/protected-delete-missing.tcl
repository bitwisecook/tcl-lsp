interp create child; catch {puts $missing[interp delete child]}; puts [interp eval child {set x 1}]
