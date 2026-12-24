S=/tmp/claude-0/s/431848719114/scratchpad
until grep -q '^deny ' /tmp/claude-0/-home-user-tcl-lsp/c40cf20f-f73f-5ac0-9d39-3f8a3de76986/tasks/b0xnrf6y6.output; do sleep 20; done
cd $S; timeout 3000 python3 nx/deep.py tcl-3347b 8.6
bash $S/g.sh w3347 3347 "other_frame_code_cli_opt" "tcl-compiler tcl-cli tcl-registry"
for v in 8.4 8.5 8.6 9.0 9.1; do python3 u0/gen.py tcl-3347 $v; python3 nx/gen.py tcl-3347 $v 5; done
python3 $S/xp/tl.py tcl-mg84 tcl-3347 4 --profile full
