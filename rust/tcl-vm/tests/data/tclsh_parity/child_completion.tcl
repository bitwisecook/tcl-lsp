# What a child interpreter's completion hands its parent (#3074).
proc show {what code result} {
    global errorInfo errorCode
    puts "$what: $code {$result}\n$errorInfo\n$errorCode"
}
interp create c
interp create {c d}
catch {error first}
show command [catch {c eval {error plain}} r] $r
set s {error plain info {A B}}
show word [catch {c eval $s} r] $r
show path [catch {interp eval c $s} r] $r
show nested [catch {interp eval {c d} $s} r] $r
show self [catch {interp eval {} $s} r] $r
show return [catch {interp eval c return 5} r] $r
show code [catch {interp eval c {return -code 7 x}} r] $r
show error-return [catch {interp eval c {return -code error -errorcode Q x}} r] $r
proc p {} {interp eval c {error inner}}
show procedure [catch p r] $r
proc q {} {
    c eval {
        proc z {} {error deep}
        z
    }
}
show line [catch q r] $r
c alias back interp eval c
show reentered-return [catch {c eval {catch {back return 5}}} r] $r
