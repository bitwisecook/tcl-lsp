proc work {} {
interp create c
interp delete c
while 1 {interp eval c {set y 1}; break}
}
work
