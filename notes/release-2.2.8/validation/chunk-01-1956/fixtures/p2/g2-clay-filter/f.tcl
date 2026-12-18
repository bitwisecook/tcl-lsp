# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method flt {} {return [next]}
    filter flt
    method m {} {return 1}
}
set o [Foo new]
$o m
