# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    clay set option/foo default 1
    method m {} {return 1}
}
set o [Foo new]
$o m
