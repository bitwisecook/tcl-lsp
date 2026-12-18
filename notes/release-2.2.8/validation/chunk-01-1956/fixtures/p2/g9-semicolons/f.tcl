# tcl-dialect: tcl8.6
package require clay; clay::define Foo {method m {} {return 1}; method n {} {return 2}}; [Foo new] m
