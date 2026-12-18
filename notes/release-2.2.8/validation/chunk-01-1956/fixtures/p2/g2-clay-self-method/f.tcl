# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    self method sm {} {return 1}
    method m {} {return 1}
}
set o [Foo new]
$o m
