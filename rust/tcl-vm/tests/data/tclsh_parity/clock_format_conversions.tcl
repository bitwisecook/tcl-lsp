# Every `clock format` conversion, plain and under `%E` and `%O`.
set L {a b c d e f g h i j k l m n o p q r s t u v w x y z}
set L [concat $L [string toupper $L] % "{ }" + -]
foreach t {1234567890 -5000000000} {
  foreach p {"" E O} {
    foreach l $L {
      puts [list $t %$p$l [catch {clock format $t -format <%$p$l> -gmt 1} r] $r]
    }
  }
  puts [list dangle [catch {clock format $t -format %E -gmt 1} r] $r [catch {clock format $t -format a% -gmt 1} r] $r [catch {clock format $t -gmt 1} r] $r]
}
