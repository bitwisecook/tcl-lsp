proc p {} {set i 1; catch {foo} a($i); return [array exists a]}
proc q {} {set i 1; catch {foo} a($i) o($i); return [array exists o]}
proc r {} {set i 1; catch {foo} {a($i)}; return [array exists a]}
