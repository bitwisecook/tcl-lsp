# tcl-dialect: tcl8.6
package require clay
clay::define Base {
    method m {} {return 1}
}
clay::define Foo {
    superclass Base
    method m {} {return [next]}
}
