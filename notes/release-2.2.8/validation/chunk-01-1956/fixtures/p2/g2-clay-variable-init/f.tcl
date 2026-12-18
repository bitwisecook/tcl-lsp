# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    variable v 1
    method m {} {variable v; return $v}
}
set o [Foo new]
$o m
