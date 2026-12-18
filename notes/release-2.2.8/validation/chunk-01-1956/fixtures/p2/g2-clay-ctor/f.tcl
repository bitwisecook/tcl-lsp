# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    constructor {args} {set x 1; my m}
    method m {} {return 1}
}
set o [Foo new]
$o m
