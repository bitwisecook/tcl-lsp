# tcl-dialect: tcl8.6
package require tool
tool::define Foo {}
tool::define Foo destructor {set x $undefinedvar}
