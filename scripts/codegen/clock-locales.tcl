#!/usr/bin/env tclsh
# Write rust/tcl-cmd-core/vendor/tcl_clock/locales.txt from the catalogues of the
# Tcl 9.0 that runs this script. Usage: scripts/codegen/clock-locales.tcl OUTPUT
package require Tcl 9.0-

set lists {
    DAYS_OF_WEEK_ABBREV DAYS_OF_WEEK_FULL LOCALE_ERAS LOCALE_NUMERALS
    MONTHS_ABBREV MONTHS_FULL
}

clock format 0 -format %x
foreach file [glob -directory $::tcl::clock::LibDir/msgs *.msg] {
    clock format 0 -format %x -locale [file rootname [file tail $file]]
}

set out [open [lindex $argv 0] w]
fconfigure $out -encoding utf-8 -translation lf
set catalogues [dict get $::msgcat::Msgs ::tcl::clock]
foreach locale [lsort [dict keys $catalogues]] {
    puts $out "\[$locale\]"
    dict for {key value} [lsort -stride 2 [dict get $catalogues $locale]] {
	if {$key in $lists} {
	    set value [list {*}$value]
	}
	if {[string first \n $value] >= 0} {
	    error "$locale $key has more than one line"
	}
	puts $out [string trimright "$key $value"]
    }
}
close $out
