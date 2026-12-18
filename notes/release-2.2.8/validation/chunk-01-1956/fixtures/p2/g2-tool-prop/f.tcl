# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    property p 1
    method m {} {return 1}
}
set o [Foo new]
$o m
