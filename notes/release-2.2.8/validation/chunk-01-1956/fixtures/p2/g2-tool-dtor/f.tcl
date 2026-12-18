# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    destructor {my m}
    method m {} {return 1}
}
set o [Foo new]
$o m
