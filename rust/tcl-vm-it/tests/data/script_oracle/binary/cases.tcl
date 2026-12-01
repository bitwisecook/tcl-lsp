# The binary command, compared with tclsh 8.4.20 to 9.1.0. Each case is named
# after the former tcl-vm unit test whose behaviour it observes.

## binary_private_tokens_follow_the_release
list [namespace exists ::tcl::binary::encode] [info commands ::tcl::binary::encode::hex]

## binary_unselected_member_is_a_guest_error
binary unselected_binary_member

## binary_counted_format_a1
binary format a1 A

## binary_counted_format_a1_with_nul_tail
set ::errorCode SEEDED
list [catch {binary format "a1\x00TAIL" A} m] [string map {\x00 <NUL>} $m] $::errorCode

## binary_counted_format_a1_with_c0_80_tail
set ::errorCode SEEDED
list [catch {binary format "a1\xc0\x80TAIL" A} m] $m $::errorCode

## binary_counted_scan_assigns_the_reached_field
set assigned SEEDED
list [binary scan AB a1 assigned] $assigned

## binary_counted_scan_with_c0_80_tail_keeps_the_reached_assignment
set assigned SEEDED
list [catch {binary scan AB "a1\xc0\x80TAIL" assigned} m] $m $assigned

## binary_format_then_scan_letters_and_double
set formatted [binary format c*d {65 66} 1.25]
list [binary scan $formatted a2d letters number] $letters $number

## binary_scan_list_and_scalar_results
set formatted [binary format c*d {65 66} 1.25]
binary scan $formatted a2d letters number
list [string length $formatted] [llength $letters] [expr {$number * 2}]

## binary_codec_results_roundtrip_through_format_and_scan
binary scan [binary decode hex 4142] a* x
list $x [binary encode hex [binary format a* AB]]

## binary_decode_selector_keeps_guest_success
binary decode hex 41

## binary_decode_unknown_codec_is_a_guest_error
binary decode not-a-codec 41

## public_binary_line_length_rejects_a_bad_count
list [catch {binary encode base64 -maxlen bad abc} m] $m $::errorCode

## public_binary_line_length_rejects_a_negative_count
list [catch {binary encode base64 -maxlen -1 abc} m] $m $::errorCode

## public_binary_line_length_accepts_a_count
binary encode base64 -maxlen 4 abcdefgh
