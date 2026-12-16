interp create child; catch {puts [list $arr($nested(k)[interp delete child])]}; puts [interp eval child {set x 1}]
