# tcl-dialect: tcl8.6
oo::object create obj
oo::objdefine obj {
    method m {} {return 1}
}
obj m
