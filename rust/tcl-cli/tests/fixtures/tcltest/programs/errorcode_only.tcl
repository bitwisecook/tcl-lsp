package require tcltest
namespace import ::tcltest::*
test a b -errorCode {TCL WRONGARGS} -body {string length} -result {wrong # args: should be "string length string"}
