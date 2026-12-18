# tcl-dialect: tcl8.6
package require tool
set body {method m {} {return 1}}
tool::define Foo $body
[Foo new] m
