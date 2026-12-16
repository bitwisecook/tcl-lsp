set packageVersion [package require tcltest]
set patterns [namespace eval ::tcltest {namespace export}]
set qualified [namespace eval ::tcltest {lsort [info commands ::tcltest::*]}]
set effective {}
foreach command $qualified {
    set name [namespace tail $command]
    foreach pattern $patterns {
        if {[string match $pattern $name]} {
            lappend effective $name
            break
        }
    }
}

proc ::auditImport {label pattern} {
    set scope ::auditTcltest::$label
    namespace eval $scope {}
    set status [catch {namespace eval $scope [list namespace import $pattern]} message]
    set originals {}
    foreach command [lsort [info commands ${scope}::*]] {
        lappend originals [namespace origin $command]
    }
    puts [join [list $label $status $originals $message] \t]
}

puts [join [list patchlevel [info patchlevel]] \t]
puts [join [list package $packageVersion] \t]
puts [join [list patterns $patterns] \t]
puts [join [list commands $qualified] \t]
puts [join [list effective [lsort $effective]] \t]
puts [join [list package_script [package ifneeded tcltest $packageVersion]] \t]
auditImport wildcard ::tcltest::*
auditImport test_glob ::tcltest::test*
auditImport exact_cleanup ::tcltest::cleanupTests
auditImport exact_bytestring ::tcltest::bytestring
auditImport exact_iterations ::tcltest::testIterations
