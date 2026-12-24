proc work {} {
interp create c
interp delete c
catch {interp eval c {set y 1}} m; puts $m
}
work
