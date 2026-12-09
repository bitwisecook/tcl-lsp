foreach f [glob -nocomplain *.err] {
    set ERR($f) x
}
set ERR(a-tcl) 2


# -------------
# optimised: 2 rewrite(s)
# O109  Eliminate dead store
# O109  Eliminate dead store
