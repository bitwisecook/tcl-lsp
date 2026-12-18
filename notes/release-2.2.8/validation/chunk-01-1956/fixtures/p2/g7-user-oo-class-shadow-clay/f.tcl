# tcl-dialect: tcl8.6
package require clay
proc clay::define {n b} {return x}
clay::define Foo {
    method m {} {return 1}
}
