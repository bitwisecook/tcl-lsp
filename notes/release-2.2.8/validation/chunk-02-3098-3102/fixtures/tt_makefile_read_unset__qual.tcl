package require tcltest
set f [::tcltest::makeFile hello f3112.txt]
::tcltest::test t1 {d} -body {::tcltest::viewFile $g} -result hello
::tcltest::removeFile f3112.txt
