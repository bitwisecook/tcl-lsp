# tcl-dialect: tcl8.6
package require clay
set a [list Foo {method m {} {return 1}}]
clay::define {*}$a
[Foo new] m
