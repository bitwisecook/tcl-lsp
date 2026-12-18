package require tcltest
set f [::tcltest::makeFile hello f3112.txt]
::tcltest::test t1 {d} -body {::tcltest::viewFile f3112.txt} -result hello
::tcltest::removeFile f3112.txt
