# tcl-dialect: tcl8.6
set c Foo
oo::class create $c {}
oo::define $c {
    method m {} {return 1}
}
