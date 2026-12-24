proc work {} {
interp create c
interp delete c
if 1 {interp eval c {set y 1}}
}
work
