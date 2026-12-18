# tcl-dialect: tcl8.6
oo::class create Foo {
    constructor {} {puts $nosuchvar}
    destructor {puts $nosuchvar2}
    method m {} {puts $nosuchvar3}
}
