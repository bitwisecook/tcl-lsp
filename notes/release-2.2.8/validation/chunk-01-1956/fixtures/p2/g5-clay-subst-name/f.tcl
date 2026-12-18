# tcl-dialect: tcl8.6
package require clay
set ns ::ns
namespace eval $ns {}
clay::define ${ns}::Foo {
    method m {} {return 1}
}
