# tcl-dialect: tcl8.6
package require tool
tool::define Foo {}
tool::define Foo constructor {} {set x 1}
