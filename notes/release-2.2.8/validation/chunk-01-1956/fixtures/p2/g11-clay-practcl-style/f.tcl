# tcl-dialect: tcl8.6
package require clay
clay::define ::practcl::foo {
    superclass ::oo::object
    method m {} {return 1}
}
