# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {} {return $nosuchvar}
}
set o [Foo new]
$o m
