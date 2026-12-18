# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {d} {return [dict getnull $d a]}
}
