# tcl-dialect: tcl8.6
package require oo::dialect
oo::dialect::create ::mydef
mydef::define Foo {
    method m {} {return 1}
}
