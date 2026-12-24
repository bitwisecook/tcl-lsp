package require tcltest
namespace import ::tcltest::*
makeFile a b c d e
cleanupTests a b c
removeFile
