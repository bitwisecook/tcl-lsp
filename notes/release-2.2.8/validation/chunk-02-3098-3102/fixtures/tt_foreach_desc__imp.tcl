package require tcltest
namespace import ::tcltest::*
foreach i {1 2} {
    test t$i "case $i" -body {}
}
