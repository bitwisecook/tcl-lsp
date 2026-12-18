package require tcltest
namespace import ::tcltest::*
namespace forget ::tcltest::*
catch {test t1 d -body {set x 1}}
catch {test t2 d -body {puts $x}}
