# tcl-dialect: tcl8.6
package require clay
oo::class create Foo {
    method m {d} {return [dict getnull $d a]}
}
