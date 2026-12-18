# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    method run {} {socket -server [namespace code [list my connect]] 0}
    method connect {sock ip port} {return 1}
}
