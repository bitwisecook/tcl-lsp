# tcl-dialect: tcl8.6
package require clay
set body {method m {} {return 1}}
clay::define Foo $body
[Foo new] m
