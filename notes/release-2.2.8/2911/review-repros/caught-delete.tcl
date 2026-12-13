interp create child
catch {interp delete child}
interp eval child {set x VALUE}
