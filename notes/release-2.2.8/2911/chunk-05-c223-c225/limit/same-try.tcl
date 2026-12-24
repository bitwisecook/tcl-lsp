proc work {} {
interp create c
interp delete c
try {interp eval c {set y 1}} finally {}
}
work
