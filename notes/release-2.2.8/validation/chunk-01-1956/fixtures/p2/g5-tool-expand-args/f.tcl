# tcl-dialect: tcl8.6
package require tool
set a [list Foo {method m {} {return 1}}]
tool::define {*}$a
[Foo new] m
