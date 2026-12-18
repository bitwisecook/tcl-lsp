# tcl-dialect: tcl8.6
package require clay
clay::define Foo {method m {} {my n}; method n {} {return 1}}
