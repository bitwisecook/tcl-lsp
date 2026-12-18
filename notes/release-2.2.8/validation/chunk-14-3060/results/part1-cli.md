| repro | tcl8.6 | clear | E003@5:36; E003@6:40; E003@7:46 | ok |
| repro | tcl9.0 | clear | E003@5:36; E003@6:40; E003@7:46 | ok |
| repro | tcl9.1 | clear | E003@5:36; E003@6:40; E003@7:46 | ok |
| forms2 | tcl8.6 | clear | E003@5:36; E003@6:40; E003@7:46 | ok |
| forms2 | tcl9.0 | clear | E003@5:36; E003@6:40; E003@7:46 | ok |
| forms2 | tcl9.1 | clear | E003@5:36; E003@6:40; E003@7:46 | ok |
| c-noname | tcl8.6 | E002@2:1 | clear | error: wrong # args: should be "::tcl::chan::core create objectName ?arg ...?" |
| c-noname | tcl9.0 | E002@2:1 | clear | error: wrong # args: should be "::tcl::chan::core create objectName ?arg ...?" |
| c-noname | tcl9.1 | E002@2:1 | clear | error: wrong # args: should be "::tcl::chan::core create objectName ?arg ...?" |
| c-norequire | tcl8.6 | W120@1:8 | W120@1:8 | error: invalid command name "::tcl::chan::core" |
| c-norequire | tcl9.0 | W120@1:8 | W120@1:8 | error: invalid command name "::tcl::chan::core" |
| c-norequire | tcl9.1 | W120@1:8 | W120@1:8 | error: invalid command name "::tcl::chan::core" |
