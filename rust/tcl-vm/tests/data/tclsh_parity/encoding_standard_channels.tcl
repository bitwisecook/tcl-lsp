encoding system iso8859-2
set used [list [fconfigure stdout -encoding] [fconfigure stdin -encoding]]
encoding system utf-8
puts [list $used [fconfigure stdout -encoding] [fconfigure stderr -encoding]]
