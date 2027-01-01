# A `try` the release runs, rather than compiles, adds a frame per script.
if {[info tclversion] < 8.6} exit
proc v s {catch {uplevel #0 $s}; puts "$::errorInfo"; puts --}
set b {error e}
v {try $b on ok {} {}}
v {try {error e} on ok {} {}}
v {try {error e} on ok {a b} {}}
v {try {error y} on error {a b} {error e}}
v {try {error y} trap {} {a b} {
 error e}}
v {try {error y} on error {a b} {error w} finally {error e}}
v {try {error y} on error {a b} {error e} finally {}}
v {try {error y} on ok {a b} {error w} finally {error e}}
v {try {error y} finally {error e}}
proc q {} {global a b; try {error y} on ok {a b} {error w} finally {}}
v q
proc q {} {try {error y} on ok {a(1) b} {error w} finally {}}
v q
proc q {} {try {error y} on error {a(1) b} {error w} finally {}}
v q
