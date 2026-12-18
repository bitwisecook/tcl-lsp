package require tcltest
namespace import ::tcltest::test
foreach i {1 2} {
    test t$i "case $i" -body {}
}
