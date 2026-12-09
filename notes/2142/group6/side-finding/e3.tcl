foreach f [glob -nocomplain *.err] {
    set ERR($f) x
}
set ERR(a-tcl) 2
set ERR(a-c) 3
set ERR(b-tcl) 5
