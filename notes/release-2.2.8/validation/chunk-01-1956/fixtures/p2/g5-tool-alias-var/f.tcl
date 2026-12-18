# tcl-dialect: tcl8.6
package require tool
set d ::tool::define
$d Foo {
    method m {} {return 1}
}
[Foo new] m
