# tcl-dialect: tcl8.6
oo::class create Foo {
    constructor {args} {set x 1; my m}
    destructor {my m}
    method m {} {return 1}
}
