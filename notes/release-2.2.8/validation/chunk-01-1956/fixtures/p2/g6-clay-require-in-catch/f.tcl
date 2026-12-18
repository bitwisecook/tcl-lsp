# tcl-dialect: tcl8.6
catch {package require clay}
clay::define Foo {
    method m {} {return 1}
}
