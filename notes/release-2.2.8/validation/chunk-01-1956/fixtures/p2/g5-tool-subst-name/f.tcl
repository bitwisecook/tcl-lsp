# tcl-dialect: tcl8.6
package require tool
set ns ::ns
namespace eval $ns {}
tool::define ${ns}::Foo {
    method m {} {return 1}
}
