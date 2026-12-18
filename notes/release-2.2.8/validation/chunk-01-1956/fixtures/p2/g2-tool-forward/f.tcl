# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    forward f string length
    method m {} {return [my f abc]}
}
set o [Foo new]
$o m
