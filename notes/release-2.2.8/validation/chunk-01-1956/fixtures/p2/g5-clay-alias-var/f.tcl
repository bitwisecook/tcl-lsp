# tcl-dialect: tcl8.6
package require clay
set d ::clay::define
$d Foo {
    method m {} {return 1}
}
[Foo new] m
