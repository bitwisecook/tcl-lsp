proc show {tag source} {
    catch {uplevel #0 $source}
    puts "$tag: [string map [list \n { | }] $::errorInfo]"
}
show uplevel-leading {
# leading line
set y "a"b}
catch {eval {
# leading line
set y "a"b}}
puts "eval-leading: [string map [list \n { | }] $::errorInfo]"
