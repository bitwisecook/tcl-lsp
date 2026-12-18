# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    Ensemble e {} {}
    method m {} {return 1}
}
set o [Foo new]
$o m
