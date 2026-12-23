proc x {} {return RAN}
proc p {} {
set x VAL
switch -- {$x} {a {puts a} default {puts d}}
switch -exact -- {$x} {$x} {puts same} default {puts diff}
switch -- {[x]} {a {puts a} default {puts d}}
switch -exact -- {[x]} {[x]} {puts same} default {puts diff}
switch -- {\n} {a {puts a} default {puts d}}
switch -exact -- {\n} {\n} {puts same} default {puts diff}
switch -- {a$x [x]\t} {a {puts a} default {puts d}}
switch -exact -- {a$x [x]\t} {a$x [x]\t} {puts same} default {puts diff}
switch -- \n {a {puts a} default {puts d}}
switch -exact -- \n \n {puts same} default {puts diff}
switch -- a\tb {a {puts a} default {puts d}}
switch -exact -- a\tb a\tb {puts same} default {puts diff}
switch -- "a\n$x" {a {puts a} default {puts d}}
switch -exact -- "a\n$x" "a\n$x" {puts same} default {puts diff}
switch -- "\$x" {a {puts a} default {puts d}}
switch -exact -- "\$x" "\$x" {puts same} default {puts diff}
switch -- \$x {a {puts a} default {puts d}}
switch -exact -- \$x \$x {puts same} default {puts diff}
switch -- \[x\] {a {puts a} default {puts d}}
switch -exact -- \[x\] \[x\] {puts same} default {puts diff}
switch -- $x {a {puts a} default {puts d}}
switch -exact -- $x $x {puts same} default {puts diff}
switch -- [x] {a {puts a} default {puts d}}
switch -exact -- [x] [x] {puts same} default {puts diff}
switch -- a$x\n {a {puts a} default {puts d}}
switch -exact -- a$x\n a$x\n {puts same} default {puts diff}
switch -- { } {a {puts a} default {puts d}}
switch -exact -- { } { } {puts same} default {puts diff}
switch -- "" {a {puts a} default {puts d}}
switch -exact -- "" "" {puts same} default {puts diff}
switch -- {a\
  b} {a {puts a} default {puts d}}
switch -exact -- {a\
  b} {a\
  b} {puts same} default {puts diff}
switch -- "{$x}" {a {puts a} default {puts d}}
switch -exact -- "{$x}" "{$x}" {puts same} default {puts diff}
switch -- \{ {a {puts a} default {puts d}}
switch -exact -- \{ \{ {puts same} default {puts diff}
switch -- {\{} {a {puts a} default {puts d}}
switch -exact -- {\{} {\{} {puts same} default {puts diff}
switch -- \u0041 {a {puts a} default {puts d}}
switch -exact -- \u0041 \u0041 {puts same} default {puts diff}
switch -- {$x(1)} {a {puts a} default {puts d}}
switch -exact -- {$x(1)} {$x(1)} {puts same} default {puts diff}
switch -- ${x} {a {puts a} default {puts d}}
switch -exact -- ${x} ${x} {puts same} default {puts diff}
switch -- {${x}} {a {puts a} default {puts d}}
switch -exact -- {${x}} {${x}} {puts same} default {puts diff}
switch -- \\ {a {puts a} default {puts d}}
switch -exact -- \\ \\ {puts same} default {puts diff}
switch -- {\\} {a {puts a} default {puts d}}
switch -exact -- {\\} {\\} {puts same} default {puts diff}
}
p

