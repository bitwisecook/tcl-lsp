# tcl-dialect: tcl8.6
oo::class create clay {
    method m {} {return 1}
}
[clay new] m
