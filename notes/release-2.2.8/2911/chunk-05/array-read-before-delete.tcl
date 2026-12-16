interp create child; catch {list "$arr($missing[interp delete child])"}; puts [interp eval child {set x 1}]
