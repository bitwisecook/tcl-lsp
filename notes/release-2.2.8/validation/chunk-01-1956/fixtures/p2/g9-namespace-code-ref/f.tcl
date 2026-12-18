# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {} {return 1}
    method go {} {after 0 [namespace code [list my m]]}
}
