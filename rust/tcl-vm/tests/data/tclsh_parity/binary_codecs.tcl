# `binary encode` and `binary decode` check their options, pad and refuse as
# `tclBinary.c` does (#2998). The commands arrived in 8.6.
proc try {args} {
    set code [catch {uplevel #0 $args} result]
    if {$code} {
        lappend result [lindex $::errorCode 0] [lindex $::errorCode end]
    } else {
        set result [binary encode hex $result]
    }
    puts "[list $args]: $code $result"
}
proc text {args} {
    puts "[list $args]: [catch {uplevel #0 $args} result] [list $result]"
}
# A string field packs each character's low byte; the others read its text.
foreach field {a A b B H c s w f} {
    foreach value [list ☃ 1☃ é [list 1 ☃] [binary format c -23]] {
        foreach count {{} * 1} {
            set code [catch {binary format $field$count $value} result]
            if {!$code} {
                binary scan $result H* result
            }
            puts [list $field$count $value $code $result]
        }
    }
}

if {[catch {binary encode hex a}]} {
    puts [catch {binary decode hex 61}]
    return
}

foreach data {61 "61 61" 616 " 6 1\v" 6g "61 é" {}} {
    try binary decode hex $data
    try binary decode hex -strict $data
}
foreach data {
    YW YWJ YWJj Y {} = a= a== " a" "    a" abcda abcdabcda abcda= abcda== YQ==\n YWI=\n
    YWJj\n YQ==YWJj YW=J YW==J Y!W!J!j "Y W J j" === ==== é
} {
    try binary decode base64 $data
    try binary decode base64 -strict $data
}
foreach data {
    #86)C "#86)C\n" "#86)C\r\n#86)C" #04)\\#z |86)C >86)C "#86\n)C" "#8 6)C" "  #86)C" "\n#86)C"
    "\x01" !80 "!80  " "#86)Cé" "#8é6)C" {} ` "`\n#86)C" "&86)C\n86)C\n"
} {
    try binary decode uuencode $data
    try binary decode uuencode -strict $data
}
foreach data [list \0 \0\0 \0\0\0 \0\0\0\0 abc abcd [string repeat x 50]] {
    text binary encode uuencode $data
    text binary encode uuencode -maxlen 5 $data
    text binary encode base64 -maxlen 7 -wrapchar "|é" $data
}
foreach maxlen {-1 0 4 5 8 9 85 86 x 99999999999999999999} {
    text binary encode uuencode -maxlen $maxlen abcabcabc
    text binary encode base64 -maxlen $maxlen abcabcabc
}
foreach wrap [list {} \n \t\n \n\n \nx x "\r\v\f" "\r\n" " \n" é ☃] {
    text binary encode uuencode -wrapchar $wrap abcd
    text binary encode base64 -wrapchar $wrap -maxlen 3 abcd
}
text binary encode base64 -maxlen 3
text binary encode base64 -m 3 a
text binary encode base64 -maxlen x -foo 1 a
text binary decode base64 a b c
text binary encode hex a b
text binary encode hex ☃
text binary scan ☃ c v
text binary decode hex -strict [binary format a* "6\xe9"]
text binary decode base64 -strict ☃
