# tcl-dialect: tcl8.6
package require tool
tool::define Foo {}
tool::define Foo method m {} {return 1}
[Foo new] m
