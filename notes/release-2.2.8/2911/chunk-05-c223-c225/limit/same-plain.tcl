proc work {} {
interp create c
interp delete c
interp eval c {set y 1}
}
work
