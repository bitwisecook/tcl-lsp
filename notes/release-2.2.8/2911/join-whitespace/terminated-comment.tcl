puts [eval {# skip this line
} {interp create child}; interp eval child {set x 1}]
