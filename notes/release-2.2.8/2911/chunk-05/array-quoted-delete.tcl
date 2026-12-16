interp create child; catch {list "$arr([interp delete child])"}; puts [interp eval child {set x 1}]
