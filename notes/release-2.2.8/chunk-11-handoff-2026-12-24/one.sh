S=/tmp/claude-0/s/431848719114/scratchpad
bash $S/g.sh w3296 3296 "computed_expressions_cli_opt" "tcl-compiler tcl-cli tcl-registry tcl-spectcl"
cd $S; python3 xp/run.py tcl-3296 8.4,8.5,8.6,9.0,9.1 | head; python3 xp/tl.py tcl-3355 tcl-3296 4 --profile full
