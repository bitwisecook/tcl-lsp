interp create child; catch {puts [list $arr($nested([interp delete child]))]}; puts [interp eval child {set x 1}]
