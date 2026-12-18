# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {} {return 1}
    method go {} {foreach x {1 2} {my m}}
}
