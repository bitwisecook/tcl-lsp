# Channels, encodings and source, compared with tclsh 8.4.20 to 9.1.0. Cases
# that open a file write it under /tmp first and remove it; channel names are
# replaced with CHAN. Each case is named after the former tcl-vm unit test
# whose behaviour it observes.

## public_read_counts_keep_errors_and_cursor
set name /tmp/tcl-vm-oracle-read.txt
set f [open $name w]
puts -nonewline $f abcdef
close $f
set f [open $name r]
set r [list [catch {read $f bad} m] $m $::errorCode [tell $f] [catch {read $f -1} m] $m $::errorCode [tell $f] [read $f 2] [tell $f]]
close $f
file delete $name
string map [list $f CHAN] $r

## public_seek_errors_keep_conversion_order
set name /tmp/tcl-vm-oracle-seek.txt
set f [open $name w]
puts -nonewline $f abcdef
close $f
set f [open $name r]
set r [list [catch {seek $f bad invalid-origin} m] $m [tell $f] [seek $f 3] [catch {seek $f -1} m] $m $::errorCode [tell $f] [seek $f -1 current] [tell $f]]
close $f
file delete $name
string map [list $f CHAN] $r

## encoding_system_names
set before [encoding system]
set r [list [catch {encoding system \xff} m] $m $::errorCode [expr {[encoding system] eq $before}]]
encoding system $before
set r

## utf8_conversion_of_strings
set r {}
foreach input [list A \xff € "A\x00B" \ud800 \U1F600] {
    binary scan [encoding convertto utf-8 $input] H* h
    lappend r $h
}
set r

## utf8_conversion_of_a_surrogate
list [catch {encoding convertto utf-8 \ud800} m] [catch {binary scan $m H* h}] $h

## utf8_conversion_of_byte_arrays
binary scan [encoding convertto utf-8 [binary format H* 41ff00]] H* h
set h

## utf8_conversion_errors
list [catch {encoding convertto} m] $m [catch {encoding convertto no-such-encoding A} m] $m

## source_with_an_unknown_encoding
list [catch {source -encoding external-codec /tmp/tcl-vm-oracle-absent.tcl} m] $m

## source_of_a_missing_file
list [catch {source -encoding utf-8 /tmp/tcl-vm-oracle-absent.tcl} m] $m $::errorCode

## source_reads_and_closes_the_file
set name /tmp/tcl-vm-oracle-source.tcl
set f [open $name w]
puts -nonewline $f {return YES}
close $f
set before [llength [file channels]]
set r [list [source $name] [expr {[llength [file channels]] == $before}]]
file delete $name
set r

## source_with_a_nul_in_the_filename
list [catch {source "/tmp/tcl-vm-oracle\x00tail"} m] [string map {\x00 <NUL>} $m]

## source_location_of_a_script_error
set name /tmp/tcl-vm-oracle-location.tcl
set f [open $name w]
puts -nonewline $f "\nset x ONE\nset y \[error TWO\]"
close $f
set r [list [catch {source $name} m] $m [string map [list $name FILE] $::errorInfo]]
file delete $name
set r

## file_channels_inventory_and_patterns
set name /tmp/tcl-vm-oracle-channels.txt
set f [open $name w]
set r [list [expr {[lsearch -exact [file channels] $f] >= 0}] [expr {[lsearch -exact [file channels file*] $f] >= 0}] [llength [file channels no-such-channel*]] [lsort [file channels std*]] [catch {file channels a b} m] $m]
close $f
lappend r [expr {[lsearch -exact [file channels] $f] < 0}]
file delete $name
set r
