proc work {} {
interp create c
interp delete c
foreach i {1} {interp eval c {set y 1}}
}
work
