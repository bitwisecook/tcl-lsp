# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method run {} {after 0 [namespace code [list my nosuch]]}
}
