# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {} {set unused 1; return 0}
}
set o [Foo new]
$o m
