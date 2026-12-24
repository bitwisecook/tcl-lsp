# The first parse error of a script inside an unclosed bracket is the one
# reported, ahead of the missing bracket.
set scripts {}
lappend scripts puts\ \[list\ \{a\}\{b\}
lappend scripts puts\ \[list\ \{a\}\{b
lappend scripts puts\ \[list\ \"a\"b
lappend scripts puts\ \[list\ \{a\}b\]
lappend scripts puts\ \[list\ \"a\"b\]
lappend scripts puts\ \[list\ \"a
lappend scripts puts\ \[list\ \{a
lappend scripts puts\ \[list\ \[list\ \{a\}b
lappend scripts puts\ \[list\ \{a\}b\;\ foo
lappend scripts puts\ \[list\ \$x(a
lappend scripts puts\ \[list\ \$\{a
lappend scripts puts\ \"\[list\ \{a\}b\"
lappend scripts puts\ \"\[list\ \{a\}b\]\"
lappend scripts puts\ \[list\ a
lappend scripts puts\ \[list\ \{a\}\ \;\#\ x
lappend scripts puts\ \[list\ a\;foo\ \{b\}c
lappend scripts set\ x\ \[foo\ \{a\}b
lappend scripts puts\ \[
lappend scripts puts\ a\[list\ \{a\}b
lappend scripts set\ y\ \$z(\[list\ \{a\}b
lappend scripts \{a\}b\ \[c
lappend scripts puts\ \[list\ \{*\}\{a
lappend scripts puts\ \[list\ \{*\}\{a\}\{b
lappend scripts puts\ \[list\ \{a\}\\
lappend scripts lindex\ \{a\}b\ \[c
foreach s $scripts {
  puts "<$s> [info complete $s]"
  puts "  eval [catch {eval $s} m] $m"
  puts "  info $::errorInfo"
  catch {proc zz {} $s}
  puts "  proc [catch zz m] $m"
  if {$tcl_version > 8.4} {puts "  subst [catch {subst $s} m] $m"}
}
